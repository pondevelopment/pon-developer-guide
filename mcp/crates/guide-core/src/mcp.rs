use serde_json::{Value, json};

use crate::{
    model::{GuidelineBundle, GuidelineType, TemplateType},
    search::search_sections,
};

const MCP_PATH: &str = "/mcp";
const CURRENT_PROTOCOL_VERSION: &str = "2026-07-28";
const IMMEDIATELY_STALE_TTL_MS: u32 = 0;
const CURRENT_LEGACY_VERSION: &str = "2025-11-25";
const LEGACY_PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_SEARCH_QUERY_CHARS: usize = 256;
const DEFAULT_SEARCH_LIMIT: usize = 5;
const MAX_SEARCH_LIMIT: usize = 20;
const MAX_PROMPT_ARGUMENT_CHARS: usize = 20_000;

#[derive(Debug)]
pub struct RpcResponse {
    pub status: u16,
    pub body: Option<Value>,
}

pub fn dispatch_http(
    bundle: &GuidelineBundle,
    method: &str,
    path: &str,
    request: Option<&Value>,
    protocol_header: Option<&str>,
) -> RpcResponse {
    if path != MCP_PATH {
        return RpcResponse {
            status: 404,
            body: Some(json!({
                "error": "Not found",
                "content_version": bundle.content_version
            })),
        };
    }
    if method == "GET" {
        return RpcResponse {
            status: 405,
            body: None,
        };
    }
    if method != "POST" {
        return RpcResponse {
            status: 405,
            body: Some(json!({
                "error": "Method not allowed",
                "content_version": bundle.content_version
            })),
        };
    }
    let Some(request) = request else {
        return RpcResponse {
            status: 400,
            body: Some(json!({
                "error": "Expected a JSON-RPC request",
                "content_version": bundle.content_version
            })),
        };
    };
    dispatch_json_rpc(bundle, request, protocol_header)
}

pub fn dispatch_json_rpc(
    bundle: &GuidelineBundle,
    request: &Value,
    protocol_header: Option<&str>,
) -> RpcResponse {
    let Some(object) = request.as_object() else {
        return json_rpc_error(bundle, None, 400, -32600, "Invalid Request");
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return json_rpc_error(bundle, object.get("id"), 400, -32600, "Invalid Request");
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return json_rpc_error(bundle, object.get("id"), 400, -32600, "Invalid Request");
    };
    let id = object.get("id");

    if method.starts_with("notifications/") {
        return RpcResponse {
            status: 202,
            body: None,
        };
    }
    let Some(id) = id else {
        return json_rpc_error(bundle, None, 400, -32600, "Request id is required");
    };

    if method == "initialize" {
        return initialize(bundle, id, object.get("params"));
    }
    if let Err(message) = validate_request_version(method, object.get("params"), protocol_header) {
        return json_rpc_error(bundle, Some(id), 400, -32001, &message);
    }

    let params = object.get("params").unwrap_or(&Value::Null);
    match method {
        "server/discover" => cacheable_response(
            id,
            json!({
                "resultType": "complete",
                "supportedVersions": [CURRENT_PROTOCOL_VERSION, CURRENT_LEGACY_VERSION],
                "capabilities": {
                    "tools": {},
                    "resources": {},
                    "prompts": {}
                },
                "_meta": {
                    "io.modelcontextprotocol/serverInfo": {
                        "name": "pon-developer-guide",
                        "version": bundle.content_version
                    }
                },
                "instructions": "Read Pon guidelines before writing or reviewing code in a Pon repository. Use list_guidelines to find relevant content and get_guideline for complete guidance.",
                "content_version": bundle.content_version
            }),
        ),
        "ping" => success_response(id, json!({"content_version": bundle.content_version})),
        "tools/list" => cacheable_response(
            id,
            json!({
                "resultType": "complete",
                "tools": tool_definitions(),
                "content_version": bundle.content_version
            }),
        ),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str);
            let arguments = params.get("arguments").unwrap_or(&Value::Null);
            match tool_name {
                Some("list_guidelines") => {
                    tool_result(bundle, call_list_guidelines(bundle, arguments))
                }
                Some("get_guideline") => tool_result(bundle, call_get_guideline(bundle, arguments)),
                Some("search_guidelines") => {
                    tool_result(bundle, call_search_guidelines(bundle, arguments))
                }
                Some("get_template") => tool_result(bundle, call_get_template(bundle, arguments)),
                Some(_) => tool_error(bundle, "Unknown tool name"),
                None => tool_error(bundle, "Tool name is required"),
            }
            .into_response(id, bundle)
        }
        "resources/list" => cacheable_response(
            id,
            json!({
                "resultType": "complete",
                "resources": bundle.documents.iter().map(|document| {
                    json!({
                        "uri": guideline_uri(&document.metadata.id),
                        "name": document.metadata.id,
                        "title": document.metadata.title,
                        "description": document.metadata.summary,
                        "mimeType": "text/markdown"
                    })
                }).collect::<Vec<_>>(),
                "content_version": bundle.content_version
            }),
        ),
        "resources/read" => match call_read_resource(bundle, params) {
            Ok(result) => cacheable_response(id, result),
            Err(message) => json_rpc_error(bundle, Some(id), 404, -32002, &message),
        },
        "prompts/list" => cacheable_response(
            id,
            json!({
                "resultType": "complete",
                "prompts": prompt_definitions(),
                "content_version": bundle.content_version
            }),
        ),
        "prompts/get" => match call_get_prompt(bundle, params) {
            Ok(result) => success_response(id, result),
            Err(message) => json_rpc_error(bundle, Some(id), 400, -32602, &message),
        },
        _ => json_rpc_error(bundle, Some(id), 404, -32601, "Method not found"),
    }
}

fn initialize(bundle: &GuidelineBundle, id: &Value, params: Option<&Value>) -> RpcResponse {
    let requested = params
        .and_then(|value| value.get("protocolVersion"))
        .and_then(Value::as_str)
        .unwrap_or(CURRENT_LEGACY_VERSION);
    let negotiated = if LEGACY_PROTOCOL_VERSIONS.contains(&requested) {
        requested
    } else {
        CURRENT_LEGACY_VERSION
    };
    success_response(
        id,
        json!({
            "protocolVersion": negotiated,
            "capabilities": {
                "tools": {},
                "resources": {},
                "prompts": {}
            },
            "serverInfo": {
                "name": "pon-developer-guide",
                "version": bundle.content_version
            },
            "instructions": "Read Pon guidelines before writing or reviewing code in a Pon repository.",
            "content_version": bundle.content_version
        }),
    )
}

fn validate_request_version(
    method: &str,
    params: Option<&Value>,
    protocol_header: Option<&str>,
) -> Result<(), String> {
    if method == "server/discover" {
        let version = params
            .and_then(|value| value.pointer("/_meta/io.modelcontextprotocol~1protocolVersion"))
            .and_then(Value::as_str)
            .ok_or_else(|| "server/discover requires request protocol metadata".to_owned())?;
        if version != CURRENT_PROTOCOL_VERSION {
            return Err(format!(
                "Unsupported protocol version {version}; supported versions: {CURRENT_PROTOCOL_VERSION}, {CURRENT_LEGACY_VERSION}"
            ));
        }
        if protocol_header != Some(version) {
            return Err("MCP-Protocol-Version header must match request metadata".to_owned());
        }
        return Ok(());
    }

    if let Some(version) = params
        .and_then(|value| value.pointer("/_meta/io.modelcontextprotocol~1protocolVersion"))
        .and_then(Value::as_str)
    {
        if version != CURRENT_PROTOCOL_VERSION || protocol_header != Some(version) {
            return Err(
                "MCP-Protocol-Version header must match supported request metadata".to_owned(),
            );
        }
        return Ok(());
    }

    if let Some(header) = protocol_header
        && !LEGACY_PROTOCOL_VERSIONS.contains(&header)
    {
        return Err(format!("Unsupported protocol version {header}"));
    }
    Ok(())
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_guidelines",
            "title": "List Pon guidelines",
            "description": "Call this before writing or reviewing code in a Pon repository. Returns compact IDs, summaries, types, and content versions, with optional metadata filters.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": {"type": "string", "enum": ["standard", "security", "process", "testing", "template", "context"]},
                    "language": {"type": "string", "description": "Filter by programming language; all matches every language."},
                    "product": {"type": "string"},
                    "use_case": {"type": "string"}
                },
                "additionalProperties": false
            }
        },
        {
            "name": "get_guideline",
            "title": "Get a Pon guideline",
            "description": "Retrieve the complete content of a Pon guideline by ID, or just one section by its section ID.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string", "minLength": 1},
                    "section": {"type": "string", "minLength": 1}
                },
                "required": ["id"],
                "additionalProperties": false
            }
        },
        {
            "name": "search_guidelines",
            "title": "Search Pon guidelines",
            "description": "Search Pon guideline sections for relevant advice. Returns ranked matching sections and short snippets; use get_guideline to read full text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "minLength": 1, "maxLength": MAX_SEARCH_QUERY_CHARS},
                    "language": {"type": "string"},
                    "type": {"type": "string", "enum": ["standard", "security", "process", "testing", "template", "context"]},
                    "limit": {"type": "integer", "minimum": 1, "maximum": MAX_SEARCH_LIMIT}
                },
                "required": ["query"],
                "additionalProperties": false
            }
        },
        {
            "name": "get_template",
            "title": "Get a Pon template",
            "description": "Return the requested Jira, README, or pull request template for drafting a new artifact.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": {"type": "string", "enum": ["jira-bug", "jira-epic", "jira-story", "jira-task", "readme", "pull-request"]}
                },
                "required": ["type"],
                "additionalProperties": false
            }
        }
    ])
}

struct ToolOutcome {
    value: Value,
    error: bool,
}

impl ToolOutcome {
    fn success(value: Value) -> Self {
        Self {
            value,
            error: false,
        }
    }

    fn failure(message: impl Into<String>) -> Self {
        Self {
            value: json!({"error": message.into()}),
            error: true,
        }
    }

    fn into_response(self, id: &Value, bundle: &GuidelineBundle) -> RpcResponse {
        let text = match serde_json::to_string_pretty(&self.value) {
            Ok(text) => text,
            Err(error) => {
                return json_rpc_error(
                    bundle,
                    Some(id),
                    500,
                    -32603,
                    &format!("Unable to serialize tool result: {error}"),
                );
            }
        };
        success_response(
            id,
            json!({
                "resultType": "complete",
                "content": [{"type": "text", "text": text}],
                "structuredContent": self.value,
                "isError": self.error,
                "content_version": self.value.get("content_version").cloned().unwrap_or(Value::Null)
            }),
        )
    }
}

fn call_list_guidelines(bundle: &GuidelineBundle, arguments: &Value) -> ToolOutcome {
    let Ok(arguments) = arguments.as_object().ok_or("Arguments must be an object") else {
        return ToolOutcome::failure("Arguments must be an object");
    };
    if let Err(error) = allow_only(arguments, &["type", "language", "product", "use_case"]) {
        return ToolOutcome::failure(error);
    }
    let filter_type = match optional_string(arguments, "type") {
        Ok(Some(value)) if GuidelineType::parse(value).is_none() => {
            return ToolOutcome::failure(
                "type must be standard, security, process, testing, template, or context",
            );
        }
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let language = match optional_string(arguments, "language") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let product = match optional_string(arguments, "product") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let use_case = match optional_string(arguments, "use_case") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };

    let guidelines = bundle
        .documents
        .iter()
        .filter(|document| document.metadata.status == "active")
        .filter(|document| filter_type.is_none_or(|value| document.metadata.kind.as_str() == value))
        .filter(|document| {
            language.is_none_or(|value| matches_filter(&document.metadata.languages, value))
        })
        .filter(|document| {
            product.is_none_or(|value| matches_filter(&document.metadata.products, value))
        })
        .filter(|document| {
            use_case.is_none_or(|value| matches_filter(&document.metadata.use_cases, value))
        })
        .map(|document| {
            json!({
                "id": document.metadata.id,
                "title": document.metadata.title,
                "summary": document.metadata.summary,
                "type": document.metadata.kind.as_str(),
                "version": bundle.content_version
            })
        })
        .collect::<Vec<_>>();
    ToolOutcome::success(json!({
        "guidelines": guidelines,
        "content_version": bundle.content_version
    }))
}

fn call_get_guideline(bundle: &GuidelineBundle, arguments: &Value) -> ToolOutcome {
    let Ok(arguments) = arguments.as_object().ok_or("Arguments must be an object") else {
        return ToolOutcome::failure("Arguments must be an object");
    };
    if let Err(error) = allow_only(arguments, &["id", "section"]) {
        return ToolOutcome::failure(error);
    }
    let id = match required_string(arguments, "id") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let Some(document) = bundle
        .documents
        .iter()
        .find(|document| document.metadata.id == id)
    else {
        return ToolOutcome::failure(format!("Guideline not found: {id}"));
    };
    let section_id = match optional_string(arguments, "section") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    if let Some(section_id) = section_id {
        let Some(section) = document
            .sections
            .iter()
            .find(|section| section.id == section_id)
        else {
            return ToolOutcome::failure(format!(
                "Section not found in guideline {id}: {section_id}"
            ));
        };
        ToolOutcome::success(json!({
            "id": document.metadata.id,
            "title": document.metadata.title,
            "section": {
                "id": section.id,
                "title": section.title,
                "path": section.path,
                "markdown": section.markdown
            },
            "content_version": bundle.content_version
        }))
    } else {
        ToolOutcome::success(json!({
            "id": document.metadata.id,
            "title": document.metadata.title,
            "summary": document.metadata.summary,
            "type": document.metadata.kind.as_str(),
            "markdown": document.markdown,
            "content_version": bundle.content_version
        }))
    }
}

fn call_search_guidelines(bundle: &GuidelineBundle, arguments: &Value) -> ToolOutcome {
    let Ok(arguments) = arguments.as_object().ok_or("Arguments must be an object") else {
        return ToolOutcome::failure("Arguments must be an object");
    };
    if let Err(error) = allow_only(arguments, &["query", "language", "type", "limit"]) {
        return ToolOutcome::failure(error);
    }
    let query = match required_string(arguments, "query") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return ToolOutcome::failure(format!(
            "query must not exceed {MAX_SEARCH_QUERY_CHARS} characters"
        ));
    }
    let language = match optional_string(arguments, "language") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let guideline_type = match optional_string(arguments, "type") {
        Ok(Some(value)) if GuidelineType::parse(value).is_none() => {
            return ToolOutcome::failure(
                "type must be standard, security, process, testing, template, or context",
            );
        }
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let limit = match arguments.get("limit") {
        None => DEFAULT_SEARCH_LIMIT,
        Some(value) => match value.as_u64().map(|count| count as usize) {
            Some(count) if (1..=MAX_SEARCH_LIMIT).contains(&count) => count,
            _ => {
                return ToolOutcome::failure(format!(
                    "limit must be between 1 and {MAX_SEARCH_LIMIT}"
                ));
            }
        },
    };

    let hits = search_sections(&bundle.documents, query, language, guideline_type, limit)
        .into_iter()
        .map(|hit| {
            json!({
                "id": hit.document.metadata.id,
                "title": hit.document.metadata.title,
                "type": hit.document.metadata.kind.as_str(),
                "section_id": hit.section.id,
                "section_title": hit.section.title,
                "path": hit.section.path,
                "snippet": hit.snippet,
                "score": hit.score,
                "version": bundle.content_version
            })
        })
        .collect::<Vec<_>>();
    ToolOutcome::success(json!({
        "matches": hits,
        "content_version": bundle.content_version
    }))
}

fn call_get_template(bundle: &GuidelineBundle, arguments: &Value) -> ToolOutcome {
    let Ok(arguments) = arguments.as_object().ok_or("Arguments must be an object") else {
        return ToolOutcome::failure("Arguments must be an object");
    };
    if let Err(error) = allow_only(arguments, &["type"]) {
        return ToolOutcome::failure(error);
    }
    let requested_type = match required_string(arguments, "type") {
        Ok(value) => value,
        Err(error) => return ToolOutcome::failure(error),
    };
    let Some(template_type) = TemplateType::parse(requested_type) else {
        return ToolOutcome::failure(
            "type must be jira-bug, jira-epic, jira-story, jira-task, readme, or pull-request",
        );
    };
    let Some(document) = bundle
        .documents
        .iter()
        .find(|document| document.metadata.template.as_ref() == Some(&template_type))
    else {
        return ToolOutcome::failure(format!("Template not found: {requested_type}"));
    };

    let (instructions, template) = if template_type == TemplateType::Readme {
        (String::new(), document.markdown.trim().to_owned())
    } else {
        extract_template(&document.markdown)
    };
    ToolOutcome::success(json!({
        "type": requested_type,
        "id": document.metadata.id,
        "title": document.metadata.title,
        "instructions": instructions,
        "template": template,
        "content_version": bundle.content_version
    }))
}

fn extract_template(markdown: &str) -> (String, String) {
    let mut fence: Option<(char, usize, usize)> = None;
    let mut offset = 0;
    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some((fence_char, fence_len, body_start)) = fence {
            if is_fence_line(trimmed, fence_char, fence_len) {
                return (
                    markdown[..body_start].trim().to_owned(),
                    markdown[body_start..offset].trim().to_owned(),
                );
            }
        } else if let Some((fence_char, fence_len)) = fence_open(trimmed) {
            fence = Some((fence_char, fence_len, offset + line.len()));
        }
        offset += line.len();
    }
    (String::new(), markdown.trim().to_owned())
}

fn fence_open(line: &str) -> Option<(char, usize)> {
    let first = line.chars().next()?;
    if !matches!(first, '`' | '~') {
        return None;
    }
    let count = line
        .chars()
        .take_while(|character| *character == first)
        .count();
    (count >= 3).then_some((first, count))
}

fn is_fence_line(line: &str, fence_char: char, fence_len: usize) -> bool {
    let count = line
        .chars()
        .take_while(|character| *character == fence_char)
        .count();
    count >= fence_len && line[count..].trim().is_empty()
}

fn call_read_resource(bundle: &GuidelineBundle, params: &Value) -> Result<Value, String> {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return Err("Resource URI is required".to_owned());
    };
    let Some(id) = uri.strip_prefix("pon://guidelines/") else {
        return Err(format!("Unsupported resource URI: {uri}"));
    };
    let Some(document) = bundle
        .documents
        .iter()
        .find(|document| document.metadata.id == id)
    else {
        return Err(format!("Guideline resource not found: {id}"));
    };
    Ok(json!({
        "resultType": "complete",
        "contents": [{
            "uri": uri,
            "mimeType": "text/markdown",
            "text": format!(
                "<!-- content_version: {} -->\n{}",
                bundle.content_version,
                document.markdown
            )
        }],
        "content_version": bundle.content_version
    }))
}

fn prompt_definitions() -> Value {
    json!([
        {
            "name": "review_against_pon_guidelines",
            "title": "Review against Pon guidelines",
            "description": "Review a proposed change against the relevant Pon standards and security guidance.",
            "arguments": [
                {"name": "change_summary", "description": "What the change intends to do.", "required": false},
                {"name": "diff", "description": "The proposed diff or code to review.", "required": false}
            ]
        },
        {
            "name": "write_jira_story",
            "title": "Write a Jira story",
            "description": "Draft a Jira story using Pon's story template and acceptance criteria.",
            "arguments": [
                {"name": "title", "description": "Short story title.", "required": false},
                {"name": "context", "description": "Background, user need, and constraints.", "required": false}
            ]
        },
        {
            "name": "write_jira_bug",
            "title": "Write a Jira bug",
            "description": "Draft a reproducible Jira bug report using Pon's bug template.",
            "arguments": [
                {"name": "summary", "description": "Short description of the bug.", "required": false},
                {"name": "observed", "description": "What happened and steps to reproduce it.", "required": false}
            ]
        },
        {
            "name": "prepare_pull_request",
            "title": "Prepare a pull request",
            "description": "Prepare a pull request description using Pon's template and approval policy.",
            "arguments": [
                {"name": "change_summary", "description": "What changed and why.", "required": false},
                {"name": "ticket", "description": "Related issue or ticket.", "required": false},
                {"name": "qa", "description": "Testing and verification performed.", "required": false}
            ]
        }
    ])
}

fn call_get_prompt(bundle: &GuidelineBundle, params: &Value) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Prompt name is required".to_owned())?;
    let allowed_arguments = match name {
        "review_against_pon_guidelines" => &["change_summary", "diff"][..],
        "write_jira_story" => &["title", "context"][..],
        "write_jira_bug" => &["summary", "observed"][..],
        "prepare_pull_request" => &["change_summary", "ticket", "qa"][..],
        _ => return Err(format!("Unknown prompt: {name}")),
    };
    let empty_arguments = serde_json::Map::new();
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => &empty_arguments,
        Some(value) => value
            .as_object()
            .ok_or_else(|| "Prompt arguments must be an object".to_owned())?,
    };
    allow_only(arguments, allowed_arguments)?;
    for (key, value) in arguments {
        match value {
            Value::Null => {}
            Value::String(value) if !value.trim().is_empty() => {
                if value.chars().count() > MAX_PROMPT_ARGUMENT_CHARS {
                    return Err(format!(
                        "{key} must not exceed {MAX_PROMPT_ARGUMENT_CHARS} characters"
                    ));
                }
            }
            _ => return Err(format!("{key} must be a non-empty string")),
        }
    }
    let argument = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or("");
    let (description, instructions, template_type) = match name {
        "review_against_pon_guidelines" => (
            "Review a change against Pon guidelines.",
            format!(
                "Review this change against Pon's relevant guidelines. First call search_guidelines with the change's technologies and risks, then read the relevant sections using get_guideline. Report only actionable findings with guideline IDs and section IDs. If no issue is found, say so.\n\nChange summary:\n{}\n\nDiff or code:\n{}",
                argument("change_summary"),
                argument("diff")
            ),
            None,
        ),
        "write_jira_story" => (
            "Draft a Jira story using Pon's story template.",
            format!(
                "Draft a Jira story using the included Pon template. Preserve its sections, distinguish known facts from assumptions, and make acceptance criteria testable.\n\nTitle: {}\n\nContext:\n{}",
                argument("title"),
                argument("context")
            ),
            Some(TemplateType::JiraStory),
        ),
        "write_jira_bug" => (
            "Draft a Jira bug using Pon's bug template.",
            format!(
                "Draft a Jira bug report using the included Pon template. Keep observed behavior factual and make reproduction steps precise.\n\nSummary: {}\n\nObserved behavior and reproduction details:\n{}",
                argument("summary"),
                argument("observed")
            ),
            Some(TemplateType::JiraBug),
        ),
        "prepare_pull_request" => (
            "Prepare a pull request using Pon's template and approval policy.",
            format!(
                "Prepare a pull request description using the included template. Include the issue reference, QA instructions, and an appropriate Ship/Show/Ask tier based on the approval policy. Do not claim tests that were not run.\n\nChange summary:\n{}\n\nRelated ticket: {}\n\nQA performed:\n{}",
                argument("change_summary"),
                argument("ticket"),
                argument("qa")
            ),
            Some(TemplateType::PullRequest),
        ),
        _ => return Err(format!("Unknown prompt: {name}")),
    };
    let template = if let Some(template_type) = template_type {
        let document = bundle
            .documents
            .iter()
            .find(|document| document.metadata.template.as_ref() == Some(&template_type))
            .ok_or_else(|| {
                format!(
                    "Required prompt template not found: {}",
                    template_type.as_str()
                )
            })?;
        extract_template(&document.markdown).1
    } else {
        String::new()
    };
    Ok(json!({
        "resultType": "complete",
        "description": description,
        "messages": [{
            "role": "user",
            "content": {
                "type": "text",
                "text": format!("{instructions}\n\nTemplate:\n{template}\n\nContent version: {}", bundle.content_version)
            }
        }],
        "content_version": bundle.content_version
    }))
}

fn matches_filter(values: &[String], requested: &str) -> bool {
    values
        .iter()
        .any(|value| value == "all" || value.eq_ignore_ascii_case(requested))
}

fn required_string<'a>(
    arguments: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a str, String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{key} must be a non-empty string"))
}

fn optional_string<'a>(
    arguments: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value)),
        Some(_) => Err(format!("{key} must be a non-empty string")),
    }
}

fn allow_only(arguments: &serde_json::Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    if let Some(unexpected) = arguments
        .keys()
        .find(|key| !allowed.contains(&key.as_str()))
    {
        return Err(format!("unexpected argument: {unexpected}"));
    }
    Ok(())
}

fn guideline_uri(id: &str) -> String {
    format!("pon://guidelines/{id}")
}

fn tool_result(bundle: &GuidelineBundle, outcome: ToolOutcome) -> ToolOutcome {
    let mut value = outcome.value;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "content_version".to_owned(),
            Value::String(bundle.content_version.clone()),
        );
    }
    ToolOutcome {
        value,
        error: outcome.error,
    }
}

fn tool_error(bundle: &GuidelineBundle, message: &str) -> ToolOutcome {
    ToolOutcome::failure(format!(
        "{message} (content version: {})",
        bundle.content_version
    ))
}

fn cacheable_response(id: &Value, mut result: Value) -> RpcResponse {
    result["ttlMs"] = json!(IMMEDIATELY_STALE_TTL_MS);
    result["cacheScope"] = json!("private");
    success_response(id, result)
}

fn success_response(id: &Value, result: Value) -> RpcResponse {
    RpcResponse {
        status: 200,
        body: Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result
        })),
    }
}

fn json_rpc_error(
    bundle: &GuidelineBundle,
    id: Option<&Value>,
    status: u16,
    code: i64,
    message: &str,
) -> RpcResponse {
    RpcResponse {
        status,
        body: Some(json!({
            "jsonrpc": "2.0",
            "id": id.cloned().unwrap_or(Value::Null),
            "error": {
                "code": code,
                "message": message,
                "data": {"content_version": bundle.content_version}
            }
        })),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::{
        DocumentPayload, FrontMatter, GuidelineBundle, GuidelineType, Section, TemplateType,
    };

    use super::{dispatch_http, dispatch_json_rpc};

    fn bundle() -> GuidelineBundle {
        let doc =
            |id: &str, title: &str, body: &str, kind: GuidelineType, template| DocumentPayload {
                metadata: FrontMatter {
                    id: id.to_owned(),
                    title: title.to_owned(),
                    summary: format!("Use {title} guidance."),
                    kind,
                    languages: vec!["all".to_owned()],
                    use_cases: vec!["all".to_owned()],
                    products: vec!["all".to_owned()],
                    status: "active".to_owned(),
                    template,
                    name: None,
                    description: None,
                },
                markdown: body.to_owned(),
                sections: vec![Section {
                    id: "secrets".to_owned(),
                    title: "Protect secrets".to_owned(),
                    path: vec!["Protect secrets".to_owned()],
                    markdown: body.to_owned(),
                    text: body.to_owned(),
                }],
            };
        GuidelineBundle {
            content_version: "test-version".to_owned(),
            documents: vec![
                doc(
                    "owasp",
                    "OWASP",
                    "# OWASP\n\nNever commit secrets.",
                    GuidelineType::Security,
                    None,
                ),
                doc(
                    "jira-story-template",
                    "Jira story",
                    "Instructions.\n\n~~~markdown\n## User Story\nAs a user...\n~~~",
                    GuidelineType::Template,
                    Some(TemplateType::JiraStory),
                ),
            ],
        }
    }

    fn call(name: &str, arguments: serde_json::Value) -> serde_json::Value {
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        })
    }

    fn result(response: super::RpcResponse) -> serde_json::Value {
        response.body.expect("JSON response")
    }

    #[test]
    fn exposes_tools_and_lists_guidelines_with_version() {
        let tool_list_response = result(dispatch_json_rpc(
            &bundle(),
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
            None,
        ));
        assert_eq!(
            tool_list_response["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            4
        );

        let response = result(dispatch_json_rpc(
            &bundle(),
            &call("list_guidelines", json!({})),
            None,
        ));
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("owasp"));
        assert!(text.contains("test-version"));
    }

    #[test]
    fn gets_owasp_searches_secrets_and_extracts_jira_story() {
        let bundle = bundle();
        let response = result(dispatch_json_rpc(
            &bundle,
            &call("get_guideline", json!({"id":"owasp"})),
            None,
        ));
        assert!(
            response["result"]["structuredContent"]["markdown"]
                .as_str()
                .unwrap()
                .contains("Never commit secrets")
        );

        let response = result(dispatch_json_rpc(
            &bundle,
            &call("search_guidelines", json!({"query":"secrets"})),
            None,
        ));
        assert!(
            response["result"]["structuredContent"]["matches"][0]["snippet"]
                .as_str()
                .unwrap()
                .contains("secrets")
        );

        let response = result(dispatch_json_rpc(
            &bundle,
            &call("get_template", json!({"type":"jira-story"})),
            None,
        ));
        assert!(
            response["result"]["structuredContent"]["template"]
                .as_str()
                .unwrap()
                .contains("## User Story")
        );
    }

    #[test]
    fn supports_discovery_legacy_initialize_and_content_version() {
        let bundle = bundle();
        let response = result(dispatch_json_rpc(
            &bundle,
            &json!({
                "jsonrpc":"2.0","id":"d","method":"server/discover",
                "params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},"io.modelcontextprotocol/clientCapabilities":{}}}
            }),
            Some("2026-07-28"),
        ));
        assert_eq!(response["result"]["supportedVersions"][0], "2026-07-28");
        assert_eq!(response["result"]["content_version"], "test-version");

        let response = result(dispatch_json_rpc(
            &bundle,
            &json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
            None,
        ));
        assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
    }

    #[test]
    fn enforces_version_headers_and_method_route() {
        let bundle = bundle();
        let request = json!({
            "jsonrpc":"2.0","id":1,"method":"tools/list",
            "params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}
        });
        assert_eq!(
            dispatch_json_rpc(&bundle, &request, Some("2025-11-25")).status,
            400
        );
        assert_eq!(
            dispatch_http(&bundle, "GET", "/mcp", None, None).status,
            405
        );
    }

    #[test]
    fn exposes_resources_and_prompts() {
        let bundle = bundle();
        let resources = result(dispatch_json_rpc(
            &bundle,
            &json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}),
            None,
        ));
        assert_eq!(
            resources["result"]["resources"][0]["uri"],
            "pon://guidelines/owasp"
        );
        let prompts = result(dispatch_json_rpc(
            &bundle,
            &json!({"jsonrpc":"2.0","id":2,"method":"prompts/list"}),
            None,
        ));
        assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn validates_prompt_arguments_and_formats_prompt_text() {
        let bundle = bundle();
        let response = result(dispatch_json_rpc(
            &bundle,
            &json!({
                "jsonrpc":"2.0","id":1,"method":"prompts/get",
                "params":{"name":"write_jira_story","arguments":{"title":"A story"}}
            }),
            None,
        ));
        let prompt_text = response["result"]["messages"][0]["content"]["text"]
            .as_str()
            .expect("prompt text");
        assert!(prompt_text.contains("\n\nTitle: A story"));

        let response = result(dispatch_json_rpc(
            &bundle,
            &json!({
                "jsonrpc":"2.0","id":2,"method":"prompts/get",
                "params":{"name":"write_jira_story","arguments":{"unexpected":"value"}}
            }),
            None,
        ));
        assert_eq!(response["error"]["code"], -32602);
        assert_eq!(response["error"]["data"]["content_version"], "test-version");
    }
}
