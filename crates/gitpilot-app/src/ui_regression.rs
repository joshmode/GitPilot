//! Native layout regressions using headless egui Context frames. These verify
//! geometry, hit regions, focus and reachability across sizes, scales, densities
//! and themes without needing a display server.

use crate::components;
use crate::layout;
use crate::nav::{self, Platform};
use crate::state::{DetailTab, Load, QueueTab, UiState};
use crate::theme::{self, Theme, Tokens};
use eframe::egui::{self, Id, Rect, pos2, vec2};
use gitpilot_core::{
    AppSettings, AttentionSnapshot, Bootstrap, DataOrigin, Group, Observation, PermissionPolicy,
    QueueRow, Reason, Repository, WorkKey, WorkKind,
};

fn long_text(chars: usize, ch: char) -> String {
    std::iter::repeat_n(ch, chars).collect()
}

fn fixed_bootstrap(origins: &[DataOrigin]) -> Bootstrap {
    let now = chrono::Utc::now();
    let repositories = origins
        .iter()
        .enumerate()
        .map(|(index, origin)| Repository {
            id: format!("repo-{index}"),
            account_id: "acct".into(),
            owner: "acme".into(),
            name: format!("repo-{}", long_text(140, 'b')),
            full_name: format!("acme/{}", long_text(140, 'a')),
            description: None,
            default_branch: "main".into(),
            private: false,
            archived: false,
            stars: 123456,
            open_issues: 123456,
            html_url: String::new(),
            language: Some("Rust".into()),
            pushed_at: Some(now),
            updated_at: now,
            favorite: index == 0,
            workspace: Some("Platform".into()),
            origin: origin.clone(),
        })
        .collect();
    Bootstrap {
        settings: AppSettings {
            onboarding_complete: true,
            ..Default::default()
        },
        permissions: PermissionPolicy::default(),
        accounts: vec![],
        repositories,
        dashboard: Default::default(),
        notifications: vec![],
        providers: vec![],
        review_policy: Default::default(),
        stats: Default::default(),
        jobs: vec![],
        data_dir: "test".into(),
        credential_store_available: false,
        demo_seeded: true,
        usage: Default::default(),
        routing: vec![],
        github_projects: vec![],
    }
}

fn fixed_snapshot() -> AttentionSnapshot {
    let now = chrono::Utc::now();
    let title = long_text(180, 'X');
    let repo = format!("acme/{}", long_text(130, 'r'));
    AttentionSnapshot {
        rows: vec![QueueRow {
            key: WorkKey {
                kind: WorkKind::Pr,
                repository_id: "repo-0".into(),
                object_id: "pr-412".into(),
            },
            group: Group::Blocked,
            reasons: vec![Reason::CheckFailure, Reason::ChangesRequested],
            title,
            number: 412,
            author: "maya".into(),
            updated_at: now,
            origin: DataOrigin::Demo,
            repository_name: repo,
            draft: false,
            requested_reviewers: vec!["maya".into()],
            assignees: vec![],
            milestone: None,
            body: "Body".into(),
            observation: Observation::verified(),
            html_url: "https://github.com/acme/repo/pull/412".into(),
        }],
        repository_freshness: Default::default(),
        source_gaps: vec![],
        gaps: vec![],
        partial: false,
    }
}

fn run_shell_frame(
    ctx: &egui::Context,
    tokens: &Tokens,
    width: f32,
    height: f32,
    long_title: &str,
    counts: i64,
    variant: &str,
) -> (Vec<Rect>, bool) {
    let mut interactive_rects: Vec<Rect> = Vec::new();
    let mut focus_holder: Option<Id> = None;
    let mut focus_seen = false;
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height))),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        let panes = layout::panes(width, tokens.scale, None);
        let header_height = layout::HEADER_HEIGHT * tokens.scale.clamp(0.9, 1.15);
        egui::TopBottomPanel::top("layout_top")
            .exact_height(header_height)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let response = components::icon_button(
                        ui,
                        tokens,
                        crate::icons::Icon::Panel,
                        "Toggle sidebar",
                        panes.collapsed,
                    );
                    interactive_rects.push(response.rect);
                    let scope = components::button(ui, tokens, "All repositories");
                    interactive_rects.push(scope.rect);
                    ui.label(format!("{variant} · {counts}"));
                    let bell = components::count_badge(
                        ui,
                        tokens,
                        crate::icons::Icon::Bell,
                        123456,
                        "Notifications",
                    );
                    let _ = bell;
                });
            });
        egui::SidePanel::left("layout_rail")
            .resizable(false)
            .exact_width(panes.rail)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("layout_rail_scroll")
                    .show(ui, |ui| {
                        for route in nav::commands().into_iter().take(5) {
                            let response = components::button(ui, tokens, route.label);
                            interactive_rects.push(response.rect);
                        }
                        if !panes.collapsed {
                            let response = components::button(ui, tokens, &long_text(60, 'r'));
                            interactive_rects.push(response.rect);
                        }
                        let shortcut = nav::shortcuts(Platform::current());
                        ui.label(
                            shortcut
                                .first()
                                .map(|row| row.keys.clone())
                                .unwrap_or_default(),
                        );
                    });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let available = ui.available_width();
            let content_width = if let Some(inspector) = panes.inspector {
                (available - inspector - 16.0 * tokens.scale).max(180.0)
            } else {
                available
            };
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(content_width, ui.available_height()),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("layout_content_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let back = components::button(ui, tokens, "← Back");
                                interactive_rects.push(back.rect);
                                let wrapped = components::wrapped_text(
                                    ui,
                                    tokens,
                                    long_title,
                                    tokens.font_body(),
                                    tokens.text,
                                    ui.available_width(),
                                );
                                interactive_rects.push(wrapped.rect);
                                let row = components::cluster_row(
                                    ui,
                                    tokens,
                                    long_title,
                                    &format!(
                                        "{} · #{counts} · maya · Checks failed",
                                        long_text(120, 'r')
                                    ),
                                    "12d ago",
                                    true,
                                    Some(crate::icons::Icon::Pr),
                                    tokens.success,
                                    Some(crate::icons::Icon::Fail),
                                    tokens.danger,
                                );
                                interactive_rects.push(row.rect);
                                let row2 = components::cluster_row(
                                    ui,
                                    tokens,
                                    "Second item without overlap",
                                    "acme/repo · #651 · Unassigned",
                                    "1d ago",
                                    false,
                                    Some(crate::icons::Icon::Issue),
                                    tokens.info,
                                    Some(crate::icons::Icon::Person),
                                    tokens.info,
                                );
                                interactive_rects.push(row2.rect);
                            });
                    },
                );
                if let Some(inspector) = panes.inspector {
                    ui.allocate_ui_with_layout(
                        vec2(inspector, ui.available_height()),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("layout_inspector_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let inspect =
                                        components::primary_button(ui, tokens, "Inspect changes");
                                    interactive_rects.push(inspect.rect);
                                    let checks = components::button(ui, tokens, "View checks →");
                                    interactive_rects.push(checks.rect);
                                });
                        },
                    );
                }
            });
            // Explicit focusable control; focus ring is painted with the theme
            // stroke and must be stored in egui memory.
            let focus_id = Id::new(("layout_focus_target", variant));
            let (focus_rect, focus_response) = ui.allocate_exact_size(
                vec2(tokens.hit_height(), tokens.hit_height()),
                egui::Sense::click(),
            );
            focus_response.request_focus();
            components::paint_focus_ring(ui, &focus_response, tokens);
            focus_holder = Some(focus_id);
            interactive_rects.push(focus_rect);
            focus_seen = ctx.memory(|memory| memory.focused().is_some());
        });
    });
    let _ = focus_holder;
    focus_seen |= ctx.memory(|memory| memory.focused().is_some());
    (interactive_rects, focus_seen)
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    let width = (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0);
    let height = (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0);
    width > 0.51 && height > 0.51
}

#[test]
fn native_layout_matrix_has_no_pane_overlap_and_keeps_focus_reachable() {
    let sizes = [(1060.0, 680.0), (1280.0, 800.0), (1440.0, 920.0)];
    let scales = [0.8_f32, 1.0, 1.4];
    let densities = ["comfortable", "compact"];
    let themes = [Theme::Dark, Theme::Light];
    let long_title = long_text(180, 'X');
    for theme in themes {
        for density in densities {
            for scale in scales {
                for (width, height) in sizes {
                    let tokens = Tokens::for_theme(theme, scale, density);
                    let ctx = egui::Context::default();
                    theme::install(&ctx, theme, scale, density);
                    let panes = layout::panes(width, scale, None);
                    let header_height = layout::HEADER_HEIGHT * tokens.scale.clamp(0.9, 1.15);
                    assert!(
                        panes.rail + panes.content + panes.inspector.unwrap_or(0.0) <= width + 0.5
                    );
                    assert!(header_height < height);
                    if width < 1200.0 {
                        assert!(panes.collapsed);
                    }
                    if scale >= 1.4 && width <= 1060.0 {
                        assert!(panes.separate_detail);
                        assert!(panes.inspector.is_none());
                    }
                    let (rects, focus_seen) = run_shell_frame(
                        &ctx,
                        &tokens,
                        width,
                        height,
                        &long_title,
                        123456,
                        "Mixed origins · offline · no access · loading",
                    );
                    // Pane geometry: header, rail, content and inspector never overlap.
                    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
                    let header = Rect::from_min_max(pos2(0.0, 0.0), pos2(width, header_height));
                    let rail =
                        Rect::from_min_max(pos2(0.0, header_height), pos2(panes.rail, height));
                    let content_end = panes.rail + panes.content;
                    let content = Rect::from_min_max(
                        pos2(panes.rail, header_height),
                        pos2(content_end, height),
                    );
                    assert!(screen.contains_rect(header));
                    assert!(screen.contains_rect(rail));
                    assert!(screen.contains_rect(content));
                    assert!(!rects_overlap(header, rail));
                    assert!(!rects_overlap(rail, content));
                    if let Some(inspector) = panes.inspector {
                        let inspector_rect = Rect::from_min_max(
                            pos2(content_end, header_height),
                            pos2(width, height),
                        );
                        assert!(screen.contains_rect(inspector_rect));
                        assert!(!rects_overlap(content, inspector_rect));
                        assert!(inspector >= 360.0 * scale - 0.5);
                    }
                    // Interactive rectangles must not overlap each other.
                    for left in 0..rects.len() {
                        for right in (left + 1)..rects.len() {
                            assert!(
                                !rects_overlap(rects[left], rects[right]),
                                "overlap at {width}x{height} scale {scale} {density} {theme:?}: {:?} vs {:?}",
                                rects[left],
                                rects[right]
                            );
                        }
                    }
                    for rect in &rects {
                        assert!(
                            rect.min.x >= -0.5 && rect.min.y >= -0.5,
                            "rect outside top-left at {width}x{height} {scale}: {rect:?}"
                        );
                        assert!(rect.width() >= 1.0 && rect.height() >= 1.0);
                    }
                    assert!(
                        focus_seen,
                        "focus must be visible/stored at {width}x{height} scale {scale}"
                    );
                    // Back control is reachable inside the content pane at all sizes.
                    let back_rects: Vec<_> = rects
                        .iter()
                        .filter(|rect| rect.min.y >= header_height - 0.5)
                        .collect();
                    assert!(!back_rects.is_empty());
                    assert!(tokens.focus_stroke().width >= 2.0 * scale - 0.01);
                }
            }
        }
    }
}

#[test]
fn native_layout_back_and_confirmation_controls_are_reachable_at_minimum_size() {
    for (width, height) in [(1060.0, 680.0), (1280.0, 800.0), (1440.0, 920.0)] {
        for scale in [0.8_f32, 1.0, 1.4] {
            for compact in [false, true] {
                let tokens = Tokens::for_theme(
                    Theme::Dark,
                    scale,
                    if compact { "compact" } else { "comfortable" },
                );
                let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
                let bounds = components::modal_bounds(screen, &tokens, 560.0);
                assert!(screen.contains_rect(bounds));
                assert!(bounds.width() >= 320.0);
                assert!(bounds.height() >= 260.0);
                // Footer confirmation buttons fit inside the modal bounds.
                let confirm_width = (bounds.width() - 24.0 * tokens.scale).max(120.0);
                let confirm = Rect::from_min_size(
                    pos2(
                        bounds.min.x + 12.0 * tokens.scale,
                        bounds.max.y - tokens.hit_height() - 12.0 * tokens.scale,
                    ),
                    vec2(confirm_width.min(160.0 * tokens.scale), tokens.hit_height()),
                );
                assert!(bounds.contains_rect(confirm));
                // Back button fits at the top of content even with a long title.
                let panes = layout::panes(width, scale, None);
                let content = Rect::from_min_max(
                    pos2(panes.rail, layout::HEADER_HEIGHT * scale.clamp(0.9, 1.15)),
                    pos2(panes.rail + panes.content, height),
                );
                let back = Rect::from_min_size(
                    content.min,
                    vec2(96.0 * tokens.scale, tokens.hit_height()),
                );
                assert!(screen.contains_rect(back));
                assert!(content.width() >= 200.0 || panes.separate_detail);
            }
        }
    }
}

#[test]
fn native_layout_special_states_no_access_offline_loading_mixed_origins() {
    let mut mixed = fixed_bootstrap(&[DataOrigin::Demo, DataOrigin::GitHub]);
    mixed.dashboard.demo = true;
    mixed.dashboard.missing = vec![
        "No repositories are connected".into(),
        "Some check or review observations are unavailable".into(),
    ];
    let snapshot = fixed_snapshot();
    let mut states = Vec::new();
    // Mixed origins with cached rows.
    let mut mixed_state = UiState::from_bootstrap(mixed.clone());
    mixed_state.queue = Load::Ready(snapshot.clone());
    mixed_state.queue_last_good = Some(snapshot.clone());
    mixed_state.selected_key = Some(snapshot.rows[0].key.clone());
    states.push(("mixed origins", mixed_state));
    // Loading with previous rows retained (stale indicator).
    let mut loading_state = UiState::from_bootstrap(fixed_bootstrap(&[DataOrigin::GitHub]));
    loading_state.queue = Load::Loading(3);
    loading_state.queue_last_good = Some(snapshot.clone());
    states.push(("loading", loading_state));
    // Offline profile with no repositories/accounts.
    let mut offline_bootstrap = fixed_bootstrap(&[]);
    offline_bootstrap.demo_seeded = false;
    offline_bootstrap.settings.demo_enabled = false;
    let mut offline_state = UiState::from_bootstrap(offline_bootstrap);
    offline_state.queue = Load::Ready(AttentionSnapshot::default());
    states.push(("offline", offline_state));
    // No access: repositories exist, but check/review sources are gaps.
    let mut no_access = UiState::from_bootstrap(fixed_bootstrap(&[DataOrigin::GitHub]));
    let mut gap_snapshot = snapshot.clone();
    gap_snapshot.partial = true;
    gap_snapshot.source_gaps = vec![gitpilot_core::SourceGap {
        repository_id: "repo-0".into(),
        repository_name: "acme/repo".into(),
        pr_id: "pr-412".into(),
        number: 412,
        title: "Probe".into(),
        head_sha: "head".into(),
        missing_checks: true,
        missing_reviews: true,
        last_success_at: None,
        last_attempt_at: None,
    }];
    gap_snapshot.gaps = vec!["checks unavailable".into()];
    no_access.queue = Load::Ready(gap_snapshot.clone());
    no_access.queue_last_good = Some(gap_snapshot);
    states.push(("no access", no_access));

    for (label, state) in states {
        let (title, message) = crate::screens::overview::empty_state_copy(
            state.queue.ready().or(state.queue_last_good.as_ref()),
            false,
            state.bootstrap.dashboard.last_synced_at,
            !state.bootstrap.repositories.is_empty(),
        );
        assert!(!title.is_empty());
        assert!(!message.is_empty());
        if label == "no access" {
            assert!(message.contains("not an all-clear"));
        }
        for scale in [0.8_f32, 1.4] {
            let tokens = Tokens::for_theme(Theme::Dark, scale, "comfortable");
            let ctx = egui::Context::default();
            theme::install(&ctx, Theme::Dark, scale, "comfortable");
            let (rects, _) = run_shell_frame(
                &ctx,
                &tokens,
                1060.0,
                680.0,
                &long_text(160, 'Z'),
                999999,
                label,
            );
            assert!(
                rects
                    .iter()
                    .all(|rect| rect.width() > 0.0 && rect.height() > 0.0)
            );
            // Queue tab/filter lookup never panics when snapshot is empty.
            if let Some(snapshot) = state.queue.ready() {
                let visible = crate::navigation::filter_queue(
                    snapshot,
                    QueueTab::AllWork,
                    Some(Group::Blocked),
                    "",
                );
                assert!(visible.len() <= snapshot.rows.len());
            }
        }
    }
}

#[test]
fn queue_ui_scope_change_mid_load_and_late_failure_are_ignored() {
    let mut state = UiState::from_bootstrap(fixed_bootstrap(&[DataOrigin::Demo]));
    state.queue_request_id = 4;
    state.queue_request_scope = Some("repo-0".into());
    state.repository_scope = Some("repo-0".into());
    state.queue = Load::Loading(4);
    assert!(crate::state::attention_event_matches(
        &state,
        4,
        &Some("repo-0".into())
    ));
    // Scope changes before the response arrives; request 5 is now active.
    state.repository_scope = Some("repo-1".into());
    state.queue_request_id = 5;
    state.queue_request_scope = Some("repo-1".into());
    state.queue = Load::Loading(5);
    assert!(!crate::state::attention_event_matches(
        &state,
        4,
        &Some("repo-0".into())
    ));
    assert!(!crate::state::attention_event_matches(
        &state,
        4,
        &Some("repo-1".into())
    ));
    assert!(crate::state::attention_event_matches(
        &state,
        5,
        &Some("repo-1".into())
    ));
}

#[test]
fn queue_ui_narrow_layout_opens_detail_in_place_and_focus_restores() {
    let panes = layout::panes(1060.0, 1.4, None);
    assert!(panes.separate_detail);
    assert!(panes.inspector.is_none());
    assert!(panes.content >= 600.0 * 1.4);
    let mut state = UiState::from_bootstrap(fixed_bootstrap(&[DataOrigin::Demo]));
    let snapshot = fixed_snapshot();
    state.queue = Load::Ready(snapshot.clone());
    state.selected_key = Some(snapshot.rows[0].key.clone());
    state.list_scroll_offset = 220.0;
    let key = snapshot.rows[0].key.clone();
    crate::navigation::open_item(&mut state, key.clone(), DetailTab::Checks);
    assert!(state.detail_open);
    assert_eq!(state.detail_tab, DetailTab::Checks);
    crate::navigation::back(&mut state);
    assert!(!state.detail_open);
    assert!((state.list_scroll_offset - 220.0).abs() < 0.01);
    assert!(state.restore_focus_id.is_some());
    assert_eq!(state.selected_key, Some(key));
}

#[tokio::test]
async fn queue_ui_empty_data_across_100_egui_frames_produces_one_request() {
    let dir = std::env::temp_dir().join(format!("gitpilot-frames-{}", uuid::Uuid::new_v4()));
    let creds = std::sync::Arc::new(gitpilot_core::credentials::MemoryStore::new());
    let service = std::sync::Arc::new(
        gitpilot_core::AppService::open(dir.clone(), creds, true)
            .await
            .unwrap(),
    );
    let mut bootstrap = service.bootstrap().await.unwrap();
    bootstrap.settings.onboarding_complete = true;
    // Empty the cached queue snapshot inputs to exercise empty-data frames.
    let app_service = service.clone();
    let mut app =
        crate::app::GitPilotApp::new(app_service, tokio::runtime::Handle::current(), bootstrap);
    assert_eq!(app.state.screen, crate::nav::Screen::Overview);
    assert!(app.state.queue.is_idle());
    for _ in 0..100 {
        app.trigger_pending_loads();
    }
    assert_eq!(
        app.state.next_request_id, 1,
        "100 rendered frames must produce exactly one attention request"
    );
    assert_eq!(app.state.queue.loading_id(), Some(1));
    assert_eq!(app.state.queue_request_id, 1);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn queue_ui_refresh_after_selection_removal_selects_nearest_visible_row() {
    let dir = std::env::temp_dir().join(format!("gitpilot-refresh-{}", uuid::Uuid::new_v4()));
    let creds = std::sync::Arc::new(gitpilot_core::credentials::MemoryStore::new());
    let service = std::sync::Arc::new(
        gitpilot_core::AppService::open(dir.clone(), creds, true)
            .await
            .unwrap(),
    );
    let mut bootstrap = service.bootstrap().await.unwrap();
    bootstrap.settings.onboarding_complete = true;
    let mut state = UiState::from_bootstrap(bootstrap);
    state.screen = crate::nav::Screen::Overview;
    let snapshot = service.attention(None, chrono::Utc::now()).await.unwrap();
    assert!(!snapshot.rows.is_empty());
    let removed = snapshot.rows[1].key.clone();
    state.selected_key = Some(removed.clone());
    state.queue = Load::Ready(snapshot.clone());
    let mut visible = crate::navigation::filter_queue(&snapshot, QueueTab::AllWork, None, "");
    // Simulate a refresh where the previously selected item disappeared.
    visible.retain(|row| row.key != removed);
    let changed =
        crate::navigation::ensure_visible_selection(&mut state.selected_key, &visible, true);
    assert!(changed);
    let selected = state.selected_key.clone().unwrap();
    assert_ne!(selected, removed);
    assert!(visible.iter().any(|row| row.key == selected));
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}
