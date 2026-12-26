# Verification results

Run date: 2026-12-26 (redesign implementation and task 10 verification)

Environment: Windows x86_64, stable Rust/Cargo 1.101.0 (edition 2024,
workspace pinned `--locked`), isolated headless test execution. Baseline
commit before changes: `1938e219d2a68fc6d6452a9488fc39d4bb39a52e`.

## Executed

```text
cargo fmt --check
  -> exit 0

cargo clippy --workspace --all-targets --locked -- -D warnings
  -> exit 0 (no warnings)

cargo test --workspace --locked
  -> 61 app unit tests passed (0 failed)
  -> 49 gitpilot-core unit tests passed (0 failed)
  -> 43 service/database integration tests passed (0 failed)
  -> 0 doc tests
  -> 0 failed workspace-wide
```

Baseline before changes was 39 core unit + 35 integration tests (`cargo test
--workspace --locked`); all baseline tests still pass.

## Redesign test coverage

Named prefixes from the implementation plan were run individually and pass:

```text
cargo test -p gitpilot-core observation_      -> 7 tests passed
cargo test -p gitpilot-core attention_        -> 7 tests passed
cargo test -p gitpilot-app --bin gitpilot shell_         -> 7 tests passed
cargo test -p gitpilot-app --bin gitpilot queue_ui_      -> 10 tests passed
cargo test --workspace review_ui_             -> 8 tests passed
cargo test --workspace work_list_             -> 7 tests passed
cargo test --workspace project_ui_            -> 9 tests passed
cargo test -p gitpilot-app --bin gitpilot setup_ui_      -> 7 tests passed
cargo test --workspace secondary_ui_          -> 11 tests passed
cargo test -p gitpilot-app --bin gitpilot native_layout_ -> 6 tests passed
```

Coverage highlights:

- **Observations (migration v5):** successful empty review/check responses are
  distinct from failed/unavailable fetches (local fake HTTP server), failures
  preserve prior dated evidence, new heads are unknown until observed, list-only
  304 is bypassed for incomplete sources on explicit sync, v4 upgrade and fresh
  profile reopen safely, profile deletion clears observations, never-synced
  repositories report unknown freshness, and old live rows are unverified.
- **Attention queue:** seeded demo yields four unique items (#412 blocked with
  two reasons, #176 blocked with conflict/checks/requested review, #288 awaiting
  review with named request, #651 unassigned), web-console scope yields 288 and
  651, #291/#604 excluded, exact 14-day UTC stale boundary, drafts require a
  concrete blocker, unknown observations contribute no review/CI reasons,
  duplicate numbers across repositories and a 501st PR are retained.
- **Shell and layout:** all 15 routes in the single inventory including Projects
  and Setup, Shift+Command/Ctrl+R opens Repositories without refreshing,
  shortcut labels on macOS/Windows/Linux, notification count only on the bell,
  contrast targets in both themes, compact sizing, and `layout::panes` at
  1440×920, 1060×680 and 1.4 scale.
- **Queue UI / request contract:** filter intersections and visible counts,
  hidden empty groups, scope change mid-load, late failures ignored, empty data
  across 100 frames spawns one request, selection removal selects a neighbour,
  arrow navigation/wraparound, open/back restores scope/filters/search/page/
  scroll/focus, narrow detail in place, and failed/partial sources never render
  an all-clear.
- **Review and drafts:** A→B switch ignores late detail/explanation events,
  outdated check SHA disclosed separately, unanchored finding remains summary
  only, missing patches/binary/generated/2-cached-vs-11-reported states, 140%
  scale roles, Escape with draft keeps text, and demo publication is blocked
  even with permission granted.
- **Work lists:** scoped Mine/NeedsReview/Stale with and without search, multi-
  account identity requirement and repository restriction, selected-repo account
  resolution, 40-exactly/41 pagination boundary, stable empty response, Next
  enabled only with a further page, page reset and out-of-order search ignored,
  live issue draft keeps its destination when scope switches to demo data.
- **Projects:** 0/9/100 items, mixed-case labels preserved with stable first-seen
  order and Unknown last, drafts without URL/repo in All only, two owners with
  project #12 selected by account/ID, repeated issue numbers across repos do not
  cross-match, missing access, milestone `Unavailable` vs `NoIssues` vs ratio.
- **Setup/Settings:** seeded Explore demo leaves permissions/providers unchanged,
  demo-disabled offers Continue offline without reseeding, returning profile
  starts on Needs attention and persists choice, cancelled device flow clears
  codes, connected-with-no-repos is recoverable, discovery/save failures stay on
  Setup, restart preserves chosen settings/landing route; settings categories
  retain draft Save/Discard and permission impact display.
- **Secondary tools:** late commit response ignored, all four security coverage
  labels, empty evidence not treated as clean, cancelled streaming distinct
  from empty answer, draft automation distinct from approved run, denied local
  command blocked before spawn, notification read/snooze supported only when
  valid, retry only failed jobs and cancel only queued/running, draft release
  invalidated when scope changes.
- **Headless native layout regression:** egui Context frames across 1060×680,
  1280×800, 1440×920 × scales 0.8/1.0/1.4 × comfortable/compact × dark/light
  with long repository/title text, large counts and mixed origins/no-access/
  offline/loading states; asserts pane geometry non-overlap, interactive rect
  non-overlap, stored visible focus, and reachable Back/confirmation bounds.

## Native launch smoke test

An isolated Windows profile was launched with
`GITPILOT_DATA_DIR` pointing at a fresh temporary directory using the debug
binary built from this checkout (`cargo build --locked -p gitpilot-app --bin
gitpilot`). The process stayed alive for the 4-second smoke window and was then
stopped; the temporary profile was never used for writes beyond demo seeding.
It created `gitpilot.sqlite`, WAL files and `logs/`. Read-only SQLite inspection
of that isolated profile reported:

```text
schema_migrations max version -> 5
pr_observations table present -> 1
repositories -> 3
pull_requests -> 6
pr_observations rows -> 12 (demo checks + reviews observations)
PRAGMA integrity_check -> ok
```

No window capture or interactive visual inspection was performed in this
headless verification session.

## Native launch, walkthrough and capture follow-up

Run date: 2026-12-27 (follow-up completing open task-10 evidence items)

Additional headless coverage added:

- `native_layout_fresh_offline_profile_walkthrough_all_destinations`: fresh
  offline profile (`demo_default=false`), Continue offline Setup completion
  leaves permissions/providers unchanged, Projects Board/List fixture item
  identity, all 15 destinations rendered in headless egui frames, palette lookup
  for every route, and missing-permission command denial.
- `native_layout_selection_acceptance_has_no_incidental_write_or_permission_change`:
  verifies #412 failed checks + changes requested, #288 requested from maya,
  #651 unassigned issue, Checks drill-down and Back restoring filters/search/
  scroll/selection, with no audit/permission/provider mutation from selection.
- `native_layout_modal_scroll_reaches_confirmation_at_140_percent`: verifies
  wheel scrolling at 1060×680 / 140% text brings the confirmation control into
  the window; modal scrollbars are always visible while content overflows.

Native window captures were taken from the actual debug build using isolated
temporary profiles, capturing **only the target GitPilot window** (`PrintWindow`
cropped to the client rect) and never unrelated windows or full-desktop frames.
The Projects capture uses an illustrative fixture seeded only in that isolated
profile and labelled `Test fixture · Platform reliability`. Actual capture
evidence is committed in [docs/screenshots/](screenshots/) with a manifest in
[screenshots/README.md](screenshots/README.md). A debug-only
`GITPILOT_QA_VIEW` selector (compiled out of release builds) sets in-memory
navigation state for deterministic captures; no network, write, permission or
provider path is changed.

Capture review found and led to fixes for: wrapped card text overlap in project
board/list rows, modal content clipping (now bounded with an always-visible
vertical scroll area when needed), raw repository IDs in the review back row,
missing-glyph arrow characters in buttons/branch labels, demo fixture account
being shown as a live GitHub connection in Setup, sidebar count showing `0`
before the queue loaded, and project items being sorted alphabetically instead
of preserving sync/API order.

## Not executed

- Live GitHub API calls: no user credential was provided. Transport and error
  paths are covered by local fakes/fixtures; live content is not claimed as
  verified.
- Live provider calls: no paid/external credentials were provided.
- Manual native platform screen-reader accessible-name/focus check and
  second-person usability tasks: still pending; headless egui frame tests and
  semantic widget labels cover labels/focus/reachability, and native captures
  now exist, but those human/assistive-technology passes require a person and
  platform assistive tools on a display-enabled host.
- Native macOS window captures / `.app` launch validation: only Windows captures
  were taken in this environment.
- Notarization/code signing and macOS `.app` launch validation: unavailable on
  this Windows host; existing packaging script retained.
- Live Docker/Podman execution and native OS notification delivery: not verified
  on this host; the UI labels unavailable native delivery rather than faking it.
- Live Projects v2 GraphQL requests and deployed webhook receiver: fixture and
  signature/dedupe tests pass; no live token or deployment was used.

## Regression notes

- Migration upgrade test assertion advanced from schema version 4 to 5 after
  adding the additive `pr_observations` table; all other baseline tests pass
  unchanged.
- Existing overview metrics were replaced by the scoped attention queue while
  keeping brief generation in Activity and repository health in Repositories;
  service functions were retained.
- `Store::pull_requests` and `count_pull_requests` now share one predicate
  builder and bind order (repository, optional account scope, stale cutoff,
  author/reviewer, search patterns, then page only for rows) with an ID
  tiebreaker.
- Review notes and privacy boundaries are unchanged: demo writes remain blocked,
  AI remains opt-in per action, and destructive deletion still requires typed
  confirmation.
