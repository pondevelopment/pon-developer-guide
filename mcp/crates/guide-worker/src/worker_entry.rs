use std::sync::OnceLock;

use guide_core::{mcp::dispatch_http, model::GuidelineBundle};
use serde_json::{Value, json};
use worker::{Context, Env, Headers, Method, Request, Response, Result, Url, event};

const BUNDLE_JSON: &str = include_str!("../../../dist/bundle.json");
const MCP_ENDPOINT: &str = "/mcp";
const ALLOWED_ORIGINS_BINDING: &str = "ALLOWED_ORIGINS";
const CONTENT_VERSION_HEADER: &str = "X-Content-Version";
const MAX_REQUEST_BODY_BYTES: usize = 1_048_576;

static BUNDLE: OnceLock<std::result::Result<GuidelineBundle, String>> = OnceLock::new();

#[event(fetch)]
pub async fn main(mut request: Request, env: Env, _context: Context) -> Result<Response> {
    let bundle = match BUNDLE
        .get_or_init(|| serde_json::from_str(BUNDLE_JSON).map_err(|error| error.to_string()))
    {
        Ok(bundle) => bundle,
        Err(_) => {
            return response(
                Some(&json!({"error": "Guideline bundle unavailable"})),
                500,
                "unavailable",
                None,
            );
        }
    };

    let url = request.url()?;
    let origin = request.headers().get("Origin")?;
    let allowed_origins = match env.var(ALLOWED_ORIGINS_BINDING) {
        Ok(value) => value.to_string(),
        Err(_) => {
            return response(
                Some(&json!({
                    "error": "Worker origin policy is not configured",
                    "content_version": bundle.content_version
                })),
                500,
                &bundle.content_version,
                None,
            );
        }
    };
    if let Some(origin) = origin.as_deref() {
        if !is_allowed_origin(origin, &url, &allowed_origins) {
            return response(
                Some(&json!({
                    "error": "Origin not allowed",
                    "content_version": bundle.content_version
                })),
                403,
                &bundle.content_version,
                None,
            );
        }
    }

    if request.method() == Method::Options {
        if request.path() != MCP_ENDPOINT {
            return response(
                Some(&json!({
                    "error": "Not found",
                    "content_version": bundle.content_version
                })),
                404,
                &bundle.content_version,
                origin.as_deref(),
            );
        }
        return response(None, 204, &bundle.content_version, origin.as_deref());
    }

    let mut body = None;
    let method = request.method();
    if method == Method::Post && request.path() == MCP_ENDPOINT {
        let content_type = request.headers().get("Content-Type")?;
        if !content_type.as_deref().is_some_and(|value| {
            value.split(';').next().is_some_and(|media_type| {
                media_type.trim().eq_ignore_ascii_case("application/json")
            })
        }) {
            return response(
                Some(&json!({
                    "error": "Content-Type must be application/json",
                    "content_version": bundle.content_version
                })),
                415,
                &bundle.content_version,
                origin.as_deref(),
            );
        }
        let accept = request.headers().get("Accept")?;
        if !accept.as_deref().is_some_and(accepts_mcp_response) {
            return response(
                Some(&json!({
                    "error": "Accept must include application/json and text/event-stream",
                    "content_version": bundle.content_version
                })),
                406,
                &bundle.content_version,
                origin.as_deref(),
            );
        }
        let content_length = request.headers().get("Content-Length")?;
        if let Some(content_length) = content_length {
            match content_length.parse::<usize>() {
                Ok(length) if length <= MAX_REQUEST_BODY_BYTES => {}
                Ok(_) => {
                    return response(
                        Some(&json!({
                            "error": "Request body exceeds the allowed size",
                            "content_version": bundle.content_version
                        })),
                        413,
                        &bundle.content_version,
                        origin.as_deref(),
                    );
                }
                Err(_) => {
                    return response(
                        Some(&json!({
                            "error": "Content-Length must be a valid non-negative integer",
                            "content_version": bundle.content_version
                        })),
                        400,
                        &bundle.content_version,
                        origin.as_deref(),
                    );
                }
            }
        }
        let bytes = match request.bytes().await {
            Ok(bytes) if bytes.len() <= MAX_REQUEST_BODY_BYTES => bytes,
            Ok(_) => {
                return response(
                    Some(&json!({
                        "error": "Request body exceeds the allowed size",
                        "content_version": bundle.content_version
                    })),
                    413,
                    &bundle.content_version,
                    origin.as_deref(),
                );
            }
            Err(_) => {
                return response(
                    Some(&json!({
                        "error": "Could not read request body",
                        "content_version": bundle.content_version
                    })),
                    400,
                    &bundle.content_version,
                    origin.as_deref(),
                );
            }
        };
        body = match serde_json::from_slice::<Value>(&bytes) {
            Ok(value) => Some(value),
            Err(_) => {
                return response(
                    Some(&json!({
                        "error": "Request body must be valid JSON",
                        "content_version": bundle.content_version
                    })),
                    400,
                    &bundle.content_version,
                    origin.as_deref(),
                );
            }
        };
    }

    let protocol_version = request.headers().get("MCP-Protocol-Version")?;
    let result = dispatch_http(
        bundle,
        method.as_ref(),
        &request.path(),
        body.as_ref(),
        protocol_version.as_deref(),
    );
    response(
        result.body.as_ref(),
        result.status,
        &bundle.content_version,
        origin.as_deref(),
    )
}

fn accepts_mcp_response(value: &str) -> bool {
    let mut accepts_json = false;
    let mut accepts_event_stream = false;
    for media_type in value.split(',').map(str::trim) {
        let media_type = media_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        accepts_json |= media_type == "application/json";
        accepts_event_stream |= media_type == "text/event-stream";
    }
    accepts_json && accepts_event_stream
}

fn is_allowed_origin(origin: &str, request_url: &Url, allowed_origins: &str) -> bool {
    let Ok(origin_url) = Url::parse(origin) else {
        return false;
    };
    if !matches!(origin_url.scheme(), "http" | "https")
        || !origin_url.username().is_empty()
        || origin_url.password().is_some()
        || origin_url.path() != "/"
        || origin_url.query().is_some()
        || origin_url.fragment().is_some()
    {
        return false;
    }
    let canonical_origin = origin_url.origin().ascii_serialization();
    if canonical_origin == request_url.origin().ascii_serialization() {
        return true;
    }
    allowed_origins
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .any(|value| {
            Url::parse(value)
                .ok()
                .is_some_and(|allowed| allowed.origin().ascii_serialization() == canonical_origin)
        })
}

fn response(
    body: Option<&Value>,
    status: u16,
    content_version: &str,
    origin: Option<&str>,
) -> Result<Response> {
    let headers = Headers::new();
    headers.set(CONTENT_VERSION_HEADER, content_version)?;
    headers.set("Cache-Control", "no-store")?;
    headers.set("Access-Control-Allow-Methods", "POST, OPTIONS")?;
    headers.set(
        "Access-Control-Allow-Headers",
        "Accept, Content-Type, MCP-Protocol-Version",
    )?;
    headers.set("Access-Control-Expose-Headers", CONTENT_VERSION_HEADER)?;
    if let Some(origin) = origin {
        headers.set("Access-Control-Allow-Origin", origin)?;
        headers.set("Vary", "Origin")?;
    }

    match body {
        Some(body) => {
            // with_headers replaces all headers, so Content-Type must be set here.
            headers.set("Content-Type", "application/json")?;
            Ok(Response::from_json(body)?
                .with_status(status)
                .with_headers(headers))
        }
        None => Ok(Response::empty()?.with_status(status).with_headers(headers)),
    }
}
