# Native screenshots

These are **actual native captures of the GitPilot window** from this
checkout's debug build (`cargo build --locked -p gitpilot-app --bin gitpilot`)
on Windows x64, taken 2026-12-26/27 from isolated temporary profiles.

Capture notes:

- Captures use the Windows client area of the target GitPilot window only
  (`PrintWindow`, cropped to the client rect). No unrelated windows or
  full-desktop screens were captured.
- Display scale factor was 150%; file pixel dimensions are therefore 2160×1380
  for a 1440×920 logical window and 1590×1020 for a 1060×680 logical window.
- UI font scale is 1.0 except `home-dark-1060-scale140.png` (1.4).
- All profiles are isolated temporary demo profiles (no user data, no network).
  The deterministic capture selector (`GITPILOT_QA_VIEW`) is compiled only in
  debug builds and changes in-memory navigation state only.
- The Projects fixture is illustrative test data seeded only into an isolated
  profile and labelled **“Test fixture · Platform reliability”**. It is not
  seeded into live profiles.
- The design proposal images supplied with the brief were used only as
  references and are not copied or presented as native evidence.

## Captures

| File | View |
|---|---|
| `home-dark-1440.png` | Needs attention, demo queue + inspector, dark, 1440×920 |
| `home-light-1440.png` | Needs attention, light, 1440×920 |
| `home-dark-1060.png` | Needs attention at minimum width (collapsed rail), dark |
| `home-light-1060.png` | Needs attention at minimum width, light |
| `home-dark-1060-scale140.png` | Needs attention at 1060×680 with 140% text |
| `review-checks-dark-1440.png` | #412 failed-check drill-down (Checks tab), dark |
| `review-checks-light-1440.png` | #412 Checks tab, light |
| `review-checks-dark-1060.png` | #412 Checks tab at minimum width |
| `review-files-dark-1440.png` | #412 Files tab with parsed gutters and 2-of-11 disclosure |
| `review-files-light-1440.png` | #412 Files tab, light |
| `review-files-dark-1060.png` | #412 Files tab at minimum width |
| `review-288-discussion-dark-1440.png` | #288 Discussion with requested-from-maya status |
| `review-submit-confirm-dark-1440.png` | Submission confirmation modal: destination, visibility, payload, typed confirmation |
| `review-submit-confirm-dark-1060.png` | Confirmation modal at minimum width |
| `projects-board-fixture-dark-1440.png` | Projects Board over labelled cached fixture items |
| `projects-list-fixture-dark-1440.png` | Projects List over the same fixture item set |
| `overview-filter-empty-dark-1440.png` | Explicit “No matching work” filter-empty state |
| `overview-no-repos-dark-1440.png` | Explicit no-repositories/offline state |
| `setup-dark-1440.png` | Two-choice Setup (Explore demo / Connect GitHub) |
| `settings-privacy-dark-1440.png` | Categorized Settings with scrollable list and form pane |

## Still not captured / verified here

- macOS packaging/notarized `.app` launch and captures.
- Platform screen-reader announcement/navigation pass.
- Second-person usability tasks.
- 140% confirmation screenshot: the modal scroll reachability is covered by the
  headless `native_layout_modal_scroll_reaches_confirmation_at_140_percent`
  regression (wheel-scroll moves the confirmation control into the viewport);
  default-scale confirmation captures show all controls without scrolling.

To recapture on a display-enabled host, launch an isolated profile and capture
only the GitPilot window (not the full display); never replace missing captures
with the supplied proposals.
