import assert from "node:assert/strict";

const endpoint = process.env.MCP_URL ?? "http://127.0.0.1:8787/mcp";
let requestId = 0;
let contentVersion;

async function call(method, params = {}) {
  const response = await fetch(endpoint, {
    method: "POST",
    headers: {
      Accept: "application/json, text/event-stream",
      "Content-Type": "application/json",
      ...(params._meta && {
        "MCP-Protocol-Version": params._meta["io.modelcontextprotocol/protocolVersion"],
      }),
    },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: ++requestId,
      method,
      params,
    }),
  });
  const version = response.headers.get("x-content-version");
  assert.ok(version, `${method} response is missing X-Content-Version`);
  contentVersion ??= version;
  assert.equal(version, contentVersion, "content version changed during smoke test");
  assert.ok(response.ok, `${method} returned HTTP ${response.status}`);
  assert.match(
    response.headers.get("content-type") ?? "",
    /^application\/json/,
    `${method} response has wrong Content-Type`,
  );
  const payload = await response.json();
  assert.equal(payload.jsonrpc, "2.0");
  assert.ok(!payload.error, payload.error?.message ?? `${method} returned an error`);
  return payload.result;
}

await call("initialize", {
  protocolVersion: "2025-11-25",
  capabilities: {},
  clientInfo: { name: "pon-guide-smoke-test", version: "1.0.0" },
});

async function callCacheable(method, params = {}) {
  const result = await call(method, {
    ...params,
    _meta: { "io.modelcontextprotocol/protocolVersion": "2026-07-28" },
  });
  assert.ok(Number.isSafeInteger(result.ttlMs) && result.ttlMs >= 0, `${method}: invalid ttlMs`);
  assert.equal(result.cacheScope, "private", `${method}: unexpected cache scope`);
  return result;
}

await callCacheable("server/discover");
await callCacheable("resources/list");
await callCacheable("resources/read", { uri: "pon://guidelines/owasp" });
const tools = await callCacheable("tools/list");
assert.deepEqual(
  tools.tools.map(({ name }) => name).sort(),
  ["get_guideline", "get_template", "list_guidelines", "search_guidelines"].sort(),
);

const guideline = await call("tools/call", {
  name: "get_guideline",
  arguments: { id: "owasp" },
});
assert.ok(guideline.structuredContent.markdown.includes("OWASP"));

const search = await call("tools/call", {
  name: "search_guidelines",
  arguments: { query: "secrets" },
});
assert.ok(search.structuredContent.matches.length > 0);

const story = await call("tools/call", {
  name: "get_template",
  arguments: { type: "jira-story" },
});
assert.ok(story.structuredContent.template.length > 0);

const prompts = await callCacheable("prompts/list");
assert.equal(prompts.prompts.length, 4);
const storyPrompt = await call("prompts/get", {
  name: "write_jira_story",
  arguments: { title: "Smoke-test story" },
});
assert.ok(storyPrompt.messages[0].content.text.includes("Smoke-test story"));

const deniedOrigin = await fetch(endpoint, {
  method: "POST",
  headers: {
    Accept: "application/json, text/event-stream",
    "Content-Type": "application/json",
    Origin: "https://not-allowed.example",
  },
  body: JSON.stringify({
    jsonrpc: "2.0",
    id: ++requestId,
    method: "tools/list",
  }),
});
assert.equal(deniedOrigin.status, 403);
assert.equal(deniedOrigin.headers.get("x-content-version"), contentVersion);

console.log(`MCP tools passed against ${endpoint} (content version ${contentVersion}).`);
