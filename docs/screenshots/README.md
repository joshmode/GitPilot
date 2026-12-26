# Native screenshots

No native screenshots were captured in the 2026-12-26 verification session.
That environment was headless with respect to GUI capture automation; the
supplied design proposals (`01-Attention.png`, `02-Review.png`,
`03-Projects.png`, `04-Laptop.png`, `GitPilot.html`) were treated only as
references and are intentionally not copied here as substitutes.

On a display-enabled host, launch an isolated profile and capture only the
GitPilot window (not the full display):

```powershell
$env:GITPILOT_DATA_DIR = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
cargo run --locked -p gitpilot-app --bin gitpilot
```

Expected evidence set before release sign-off:

- Home / Needs attention in demo data at 1440×920 and 1060×680, light and dark.
- #412 failed-check drill-down and return; #288 Discussion.
- Projects Board and List with a labelled test fixture (demo seeds no project).
- Empty/partial source state and a confirmation dialog (including at 140% text).

Do not replace pending captures with proposal images; record any platform
limitations honestly in `docs/TEST_RESULTS.md`.
