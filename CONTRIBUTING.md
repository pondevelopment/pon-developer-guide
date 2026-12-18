# Contributing guidelines

## Guideline front matter

Every Markdown document intended for the MCP guideline catalog must begin with YAML front
matter containing:

| Field | Requirement |
| --- | --- |
| `id` | Stable, unique kebab-case identifier. Do not change it after publication. |
| `title` | Human-readable document title. |
| `summary` | One sentence that helps an AI agent decide whether to read the document. |
| `type` | One of `standard`, `security`, `process`, `testing`, `template`, or `context`. |
| `languages` | Non-empty YAML list of languages or `[all]`. |
| `use_cases` | Non-empty YAML list of use cases or `[all]`. |
| `products` | Non-empty YAML list of products or `[all]`. |
| `status` | One of `active`, `draft`, or `deprecated`. |

Template documents also require a `template` field using one of `jira-bug`, `jira-epic`,
`jira-story`, `jira-task`, `readme`, or `pull-request`. Use lowercase kebab-case values.
The indexer validates metadata and rejects duplicate IDs or invalid values. Markdown files
without front matter are skipped; add valid front matter to include a new guideline without
changing the indexer.
