---
name: pon-coding-standards
description: Use Pon's remote guidelines MCP server, with essential fallback
  rules when the server is unavailable.
id: pon-coding-standards
title: Pon coding standards
summary: Use the Pon guidelines MCP for relevant rules, with essential security and workflow fallbacks when unavailable.
type: standard
languages: [all]
use_cases: [all]
products: [all]
status: active
---

# Pon coding standards

Before writing or reviewing code in a Pon repository, use the `pon-developer-guide` MCP server:

- Call `list_guidelines` to find guidance matching the language, product, or use case.
- Call `search_guidelines` for relevant rules, then read applicable sections with `get_guideline`.
- Use `get_template` when drafting a Jira issue, README, or pull request.

If the MCP server is unavailable, keep these essential rules as fallback:

- Prefer named constants over magic numbers; share constants globally when needed across files.
- Validate and sanitize input at system boundaries.
- Use a logging library with ECS levels; never log secrets, credentials, or PII.
- Use Conventional Commits and keep pull requests focused on one issue with its ticket reference.
