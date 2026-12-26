# Feature completion matrix

Last verified: 2026-12-26 (redesign task 10 verification run).

This inventory is intentionally conservative. A feature is marked **Implemented**
only where the visible UI path calls a real service implementation. Guidelines:
[Design.md](../Design.md) and [Agent-plan.md](../Agent-plan.md) are the baseline
proposal; the implemented native product is described here.

| Area | Status | Evidence and limits |
|---|---|---|
| Native Rust/egui GUI | Implemented | `cargo run -p gitpilot-app`; all 15 routes remain directly searchable; shared shell uses 216/56 scaled rail, 56 scaled header, 360–400 inspector, responsive `layout::panes`, vector outline icons and folded-wing mark |
| Themes, density, scale | Implemented | Opaque dark/light tokens (`#17191d`, `#111317`, `#ffffff`, `#f5f6f8`, `#ff985f`), contrast-tested; 0.8–1.4 font scale; comfortable/compact hit sizes; custom paint scales with text |
| First-run Setup | Implemented | Two choices (**Explore demo** / **Connect GitHub**) with **Continue offline** when demo data is unavailable/disabled; never reseeds disabled profiles; setup completion saved with error handling; returning profiles land on Needs attention; optional provider/review/sandbox/alert setup stays in Settings |
| Demo mode | Implemented | Seeded account, 3 repositories, 6 PRs, issues, releases, checks, diffs, knowledge and notifications; demo fixtures are explicit known observations; every origin is labelled `Demo data`; mixed origins labelled separately |
| Needs attention queue | Implemented | Deterministic cross-repository queue over local cache with keyset-paged read snapshot; typed reasons; groups Blocked, Awaiting review, Stale, Unassigned; hidden empty groups; scoped counts; filters `All work`, `Pull requests`, `Issues`; reason Filter; explicit loading/error/partial/never-connected/empty states; no query per frame |
| Cache observations | Implemented | Migration v5 `pr_observations` per repository, PR, head SHA and source (`checks`/`reviews`); tracks last attempt, success, last success time and summary; failures preserve prior dated evidence and never fabricate pass/empty review; list-only 304 retries incomplete detail on explicit sync; profile deletion clears records |
| Freshness | Implemented | `Store::repository_sync_times` from `last_synced_at`; dashboard/health use oldest included sync time or unknown; pushes never imply sync; source gaps shown separately even after repo sync |
| Telegram-style queue inspector | Implemented | Single inspector from selected key; reasons link directly to Checks, Discussion or Files; issue author/assignee/milestone preserved; previous/next and arrow keys; Enter opens; Back restores scope, filters, search, page, scroll and focus; narrow layout opens detail in place with Back |
| Pull request review | Implemented | Six tabs (Overview, Files, Checks, Discussion, Commits, Review); check evidence filtered by current head with older-head disclosure; validated anchors from parsed hunks; unified/split, whitespace, missing/binary/generated/large-file states; cached vs reported file counts; reviewer recommendations, risk, readiness and links |
| Review safety and drafts | Implemented | Draft text/finding selections/preview keyed by WorkKey + head SHA; head change retains text for recovery but separates previews/anchors; Explain depth is explicit; private review distinct from Submit review; typed confirmation, destination, visibility, payload and permission shown; demo publication blocked even with permission; escape closes only nearest layer |
| Work lists | Implemented | Shared row hierarchy and request-ID/scope contract for searches/views/issues/branches; scoped Mine (`Authored by me`) and NeedsReview (`Requested from me`) resolve per account; multi-account personal views require identity and restrict repositories; shared predicate/bind order for count and rows; ID tiebreaker; Next only when `(page + 1) * page_size < total`; page reset on filter/query/scope/saved view change; empty success stable |
| Issues composer | Implemented | Live-target composer with explicit fixed destination, public visibility, typed `create` confirmation, permission gate and draft preservation on failure/scope changes; never silently retargets |
| Repositories | Implemented | Scoped health and missing signals; favorites, group assignment, branch overview, discovery, network sync; quick access favorites first then recent, compact limit of five |
| Projects | Implemented | Read-only GitHub Projects snapshot selector by account + project ID; default most recently synced open project; closed selectable; Board/List over identical cached item IDs with shared selection; exact mixed-case custom lanes, blank/unknown -> Unknown last; board-local repo filter matched by account and full_name; limited snapshot up to 100 labelled; synced time and Open on GitHub; verified cached PR/issue matching by account/repository/kind/canonical URL or compatible ID, otherwise read-only preview; missing/empty distinguished |
| Milestones and groups | Implemented | Separate Milestones and Repository groups tabs; due date, closed/total thin bar only for known positive totals, zero denominator `No issues`, missing `Unavailable`; working local group flow replaces deferred New workspace button |
| Settings | Implemented | Scrollable category list + one form pane; all nine categories retained; links to Setup and Application health; per-form draft with Save/Discard and dirty indicator; permission impact before saving; device/token flows, privacy, audit export, notification limits, sandbox policy, retention, backup, integrity, typed `DELETE` deletion and recovery preserved; explicit System (dark fallback) theme |
| Secondary tools | Implemented | Commits list + commit-specific detail/diff with request contract and deliberate empty state; People alphabetical assignments/pending reviews without ranking; Quality explicit four coverage labels with per-source recovery; Activity separates workspace-wide brief, recent events and releases with live-repo release gating and stale draft invalidation; AI workspace separates local retrieval/provider synthesis with source inspection, cost/permission/cancel; Automations separates rule list/editor, dry run, approvals and history; Local separates browsing/search from guarded commands; Jobs/notifications concise rows with read/snooze/retry/cancel only when supported and native delivery limitation labelled |
| SQLite persistence | Implemented | WAL, foreign keys, versioned migrations v1→v5, FTS5, search source mirror, indexed list queries |
| Background jobs | Implemented | Persisted queue, dedupe, recovery, retry, cancellation, bounded dispatcher, job details reachable from header even when idle; sync/review jobs dispatch through registered handlers |
| GitHub repository discovery/sync | Implemented | REST `/user/repos`, account-scoped persistence, bounded pagination, ETag conditional requests, PR details/checks/reviews/files, merged/closed windows, milestones, releases, bounded branches/commits; checks/reviews failures recorded as observations |
| GitHub OAuth / multi-account | Implemented | Public-client device flow with explicit client ID; PAT and OS keychain supported; separate account IDs, hosts and credential entries |
| Provider adapters / routing | Implemented | Independent OpenAI Responses, Anthropic, Gemini, OpenAI-compatible, Ollama and mock protocols; persisted routing/budgets/usage; model discovery; optional embeddings/hybrid retrieval with content-hash invalidation |
| AI review and publishing | Implemented | Deterministic checks, optional structured AI review, validation, dedupe, lifecycle, persisted runs, file exclusions, review-policy validation; human summary/line comments and selected-finding publishing require separate permission + typed confirmation; only validated anchors become line comments; no automatic publication |
| Knowledge / local Git / execution | Implemented | FTS5 retrieval with provenance, local doc ingestion; structured local Git inspection/search/compare; guarded allow-listed command runner with host/container policies |
| Automation engine / webhooks | Implemented | Typed triggers/conditions/actions, builder, dry run, approval gates, idempotency, history, scheduled tick; separate webhook binary verifies HMAC and dedupes deliveries |
| Notifications / release workspace / security / audit | Implemented | In-app centre with read/snooze/dedupe/quiet hours/per-repo policy; native delivery labelled unavailable where unsupported; evidence-backed release reports and guarded publication; four explicit security coverage states; audit log + TSV export; backup/integrity/typed deletion |
| macOS packaging | Partial | Existing `scripts/package-macos.sh`; not revalidated in this Windows session; signing/notarization not performed |
| Windows/Linux packaging | Partial | Windows Credential Manager compiles behind target; Linux refuses plaintext credential persistence until reviewed Secret Service backend exists; packaging/signing require target-host validation |

## Explicit limitations

1. **No real credentials are included.** Live GitHub and provider operations
   require user accounts and remain error-tested with fixtures/fakes.
2. **AI findings are never published automatically.** Publication requires
   explicit selection, preview, summary, permission and typed confirmation;
   unanchored findings remain summary-only.
3. **Host execution is not a VM.** Allow-lists, timeouts and environment
   scrubbing remain, but the OS process is not a complete isolation boundary.
4. **Projects and webhooks need live credentials/deployment.** Projects v2 has
   fixture-tested GraphQL normalization and a bounded snapshot (up to 100 items
   per project); live token verification and nested pagination beyond that
   snapshot are out of scope.
5. **Headless and native visual evidence now exist; a few manual checks remain.**
   Native window captures are committed in `docs/screenshots/` from isolated
   demo profiles (including the labelled Projects fixture and empty/no-repo
   states), and headless egui regressions cover layout/focus/scroll. A platform
   screen-reader pass, a second-person usability walkthrough, and live
   credential/daemon-dependent validation were still not performed in this
   environment.
6. **Approval/merge and writes remain denied by default.** Each external
   mutation requires its own permission and explicit confirmation; demo data
   cannot be mutated even when permissions are granted.
7. **Schema migration is additive.** Profile deletion removes observation rows.
   Rolling back UI commits must not downgrade the v5 database.
