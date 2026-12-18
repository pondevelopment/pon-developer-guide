---
id: pull-request-approval-policy
title: Pull request approval policy
summary: Use this policy to classify changes as Ship, Show, or Ask and determine the appropriate human review.
type: process
languages: [all]
use_cases: [all]
products: [all]
status: active
---

# Pull Request Approval Policy: Ship, Show, Ask

## Why this policy exists

AI-assisted coding raises code output faster than people can review it. When every change waits for the same human approval, review becomes the bottleneck and work in progress piles up.

Splitting work into smaller PRs does not solve this. PRs get smaller, but there are more of them to review. **What actually controls throughput is how much human review each change gets, not how the change is sliced.**

This policy routes each change to the lightest review that is safe for it. Changes still go through a pull request to a protected branch. The policy changes *when* a human reviews, not *whether* the change is visible.

## Sort every change with two questions

1. **How bad is the damage if it is wrong?**
2. **How fast can it be undone?**

The answers place each change in one of three tiers, a pattern widely known as [Ship / Show / Ask](https://martinfowler.com/articles/ship-show-ask.html). If a PR spans several tiers, the strictest tier applies.

| Tier | What qualifies | Review |
| --- | --- | --- |
| **Ship** | Copy, styling, docs, tests, developer tooling, patch dependency bumps | Automated checks only. Merges when the checks pass. |
| **Show** | Ordinary features and bug fixes in well-tested code, minor dependency updates | Merges behind a percentage rollout. A human reviews after merge. |
| **Ask** | Changes that lose data or break contracts others rely on (see below) | Human approval before merge. |

**Well-tested** means the behaviour you are changing is covered by automated tests that run in CI and would fail if your change broke it, and your PR adds or updates tests for the new behaviour. Unit tests with mocks are enough for logic inside one service. If the change crosses a boundary, such as a database, an external API or another service, at least one integration or contract test must exercise that boundary. If the code isn't well-tested, the change goes to Ask, or you add the missing tests first so it qualifies for Show. Coverage percentages are a useful signal in CI, but they are not the bar.

Most of our work is internal applications, where a mistake is annoying rather than costly and can be undone quickly. That is why the Ask tier is deliberately narrow.

Ship changes that run in production, such as dependency bumps, still deploy through the same staged rollout as Show. Skipping pre-merge review never means skipping the safety net.

### What always goes to Ask

* Destructive or hard-to-reverse schema changes and data migrations
* Breaking changes to APIs, events or contracts that other teams or systems depend on
* Authentication, authorization, permission logic and other security controls (for example secrets handling, encryption, input validation)
* Handling of personal, financial or otherwise regulated data
* Shared libraries and platform components used by other teams, because your rollout does not protect their consumers
* Production CI/CD pipeline and infrastructure changes
* Major dependency updates, because they may contain breaking changes
* Any change where the author is not confident about the impact

Ask changes need at least one approval from someone who understands the affected area. Use CODEOWNERS to name those people.

## Encode the tiers in the pipeline

Do not decide tiers case by case. Let the pipeline decide, so that a person is pulled in only when a check trips:

* **Path-based rules** use CODEOWNERS and path filters so that changes to `docs/`, tests or styling never wait for a human, while changes to migrations, auth or infrastructure always do.
* **Schema diff checks** fail CI, or require approval, when a migration drops or renames columns or tables.
* **API contract checks** (for example OpenAPI diffing) flag breaking changes to public or shared APIs.
* **Labels** such as `ship`, `show` and `ask`, applied automatically by those rules, make the tier visible on every PR.

## Preconditions for Show: ship first, fix fast

Shipping first and fixing fast is only safe for reversible changes when all three of these hold:

1. **Fast rollback.** The change can be rolled back or switched off within minutes.
2. **Fast alerts.** Alerts reach a human within minutes.
3. **Staged rollout.** The change reaches a small share of users first.

**If a service does not meet all three, its Show changes are treated as Ask** until it does. Staged rollout is the gap we see most often: without it, a bad change reaches every user before any alert can fire.

### Closing the gap on Cloudflare: options to pilot

These options are not yet in use. Pilot them on one low-risk service before adopting them more widely. Until a service has a proven staged rollout, its Show changes stay in Ask.

* **[Gradual deployments](https://developers.cloudflare.com/workers/versions-and-deployments/gradual-deployments/)** send a percentage of requests to the new Worker version while the rest stay on the previous version, and you can roll back to a stable version. This needs no application code changes. Instead, the GitHub Actions deploy step runs `wrangler versions upload` followed by `wrangler versions deploy <new-version>@10% <old-version>@90% -y`, rather than a plain `wrangler deploy`. Gradual deployments are available only for Workers, not for legacy Pages projects, which is one more reason to create new projects as Workers. By default, each *request* is routed independently, so one user can hit both versions. To limit the rollout to a share of *users*, enable [version affinity](https://developers.cloudflare.com/workers/versions-and-deployments/gradual-deployments/version-affinity/) or use Flagship. Also watch for version skew: static assets can return 404 across versions, and Durable Objects run only one version at a time.
* **[Flagship](https://developers.cloudflare.com/flagship/targeting/percentage-rollouts/)** is Cloudflare's feature-flag service, and an improvement on conditionals in config files. Its percentage rollouts use consistent hashing, so a given user always sees the same variant. Start at 5%, watch errors, latency and product metrics, then widen to 100%.

Start the pilot with gradual deployments, then add Flagship where you need per-feature control. Changes that lose data or break contracts that others rely on stay in Ask, whatever the rollout tooling.

## Speed levers

These practices stack on top of the tiers. Each one cuts the human time spent per change.

* **AI first pass.** AI review and automated checks catch surface issues, so humans spend their time on architecture and business logic.
* **Review intent, not code.** The AI writes a short plan up front, a human approves it in minutes, and the PR is then checked against that plan.
* **Self-review before review.** The author's AI reviews its own work before anyone else sees the PR, ideally using a different model or a fresh session.
* **Merge queue and auto-merge.** Approved changes land without someone watching over them.
* **Preview environments.** Reviewers click through the running change instead of reading the diff.

## Accountability

Lighter review does not mean less ownership.

* **Every PR has a named human owner.** For agent-authored PRs, assign the owner when the task is assigned, so that no PR waits without an owner.
* **The owner chooses the tier based on risk,** not on urgency or convenience. A large AI-generated change is not Ship just because it was fast to write.
* **The owner can explain the change** without relying on an AI tool, and has called out risks and rollout notes in the PR description.
* **The owner is available to follow up.** Open a PR only when you can act on review feedback within the same response window you expect from reviewers, and merge or roll back promptly.
* **Show changes are reviewed after merge.** The post-merge review is real: findings are fixed forward or rolled back, not ignored.

## Expectations for reviewers

* **Respond to Ask reviews within the same working day.** For example, a PR requested before noon gets a response before the end of that working day.
* **Decline explicitly.** If you cannot review in time, say so on the PR straight away so the author can ask someone else. If you do not decline, you have accepted the review. Do not silently remove yourself as a reviewer.
* **For Show reviews,** focus on what the automated checks cannot see: design, business logic and operability.
* **Block only for issues that matter:** correctness, security, data safety and contract compatibility.
* **Do not block for** style that linters and formatters already enforce, personal preferences, or an alternative approach that is no better. Mark these as non-blocking suggestions (for example with `nit:`) and approve.

## Emergency changes

During production incidents, follow the team's incident process. If an emergency bypass is used, keep the change as small as possible, record why the bypass was needed, and request a retrospective review once the incident is stable.

Review requests for an emergency change take priority over other work. A reviewer who is asked should drop what they are doing and respond.

## Precedence

Branch protection, CODEOWNERS and compliance requirements always take precedence. Where they demand more review than this policy, follow them. When in doubt, choose Ask.
