//! Pull requests list: search, views, saved views and pagination above a
//! single scrollable list. Detail lives in `review_detail`.

use crate::components;
use crate::icons::Icon;
use crate::layout;
use crate::navigation;
use crate::state::{Load, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, PrQuery, PrView, PullRequest};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrPager {
    pub page: usize,
    pub page_size: usize,
    pub total: i64,
}

impl PrPager {
    pub fn next_enabled(self) -> bool {
        (((self.page + 1) * self.page_size) as i64) < self.total
    }

    pub fn previous_enabled(self) -> bool {
        self.page > 0
    }
}

pub fn list_query_key(query: &PrQuery) -> String {
    format!(
        "{}|{}|{:?}|{}|{}|{}",
        query.repository_id.as_deref().unwrap_or("all"),
        query.account_id.as_deref().unwrap_or("any"),
        query.view,
        query.viewer.as_deref().unwrap_or(""),
        query.search.trim().to_ascii_lowercase(),
        query.page,
    )
}

pub fn build_query(state: &UiState) -> PrQuery {
    PrQuery {
        repository_id: state.repository_scope.clone(),
        account_id: None,
        search: state.pr_search.clone(),
        view: state.pr_view,
        viewer: state.bootstrap.settings.account_login.clone(),
        page: state.pr_page,
        page_size: state.pr_page_size.max(1),
    }
}

pub fn request_pr_list(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let query = build_query(state);
    let key = list_query_key(&query);
    let request_id = state.next_request();
    state.list_request_id = request_id;
    state.list_request_key = key.clone();
    state.list = Load::Loading(request_id);
    state.pr_loading = true;
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service.pull_requests(&query).await {
            Ok((rows, total)) => {
                let _ = tx.send(UiEvent::PrListLoaded {
                    request_id,
                    key,
                    rows,
                    total,
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::PrListFailed {
                    request_id,
                    key,
                    message: error.user_message(),
                });
            }
        }
    });
}

pub fn show(
    ui: &mut egui::Ui,
    _ctx: &egui::Context,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    if !state.saved_views_requested {
        state.saved_views_requested = true;
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            if let Ok(views) = service.store.saved_views("pull_requests").await {
                let _ = tx.send(UiEvent::SavedViews(views));
            }
        });
    }
    let query_key = list_query_key(&build_query(state));
    if state.list.is_idle() || (state.list_key != query_key && !state.list.is_loading()) {
        request_pr_list(state, service, runtime, tx);
    }
    components::page_header(
        ui,
        tokens,
        "Pull requests",
        "Cached open pull requests across the selected scope",
        |ui| {
            if components::button(ui, tokens, "Refresh").clicked() {
                request_pr_list(state, service, runtime, tx);
            }
            if components::button(ui, tokens, "Review policy").clicked() {
                state.review_policy_draft = state.bootstrap.review_policy.clone();
                state.palette_hint = "review_policy".into();
            }
        },
    );

    // Compact search/filter bar; active filters stay visible.
    ui.horizontal_wrapped(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.pr_search)
                .id(egui::Id::new("active_filter"))
                .hint_text("Search title, description or author")
                .desired_width(300.0 * tokens.scale),
        );
        if state.request_filter_focus {
            response.request_focus();
            state.request_filter_focus = false;
        }
        if response.changed() {
            state.pr_page = 0;
            state.list_key.clear();
        }
        egui::ComboBox::from_id_salt("pr_view_filter")
            .selected_text(pr_view_label(state.pr_view))
            .show_ui(ui, |ui| {
                for view in [
                    PrView::All,
                    PrView::Mine,
                    PrView::NeedsReview,
                    PrView::Blocked,
                    PrView::CiFailing,
                    PrView::Ready,
                    PrView::Stale,
                    PrView::RecentlyMerged,
                    PrView::HighRisk,
                ] {
                    if ui
                        .selectable_label(state.pr_view == view, pr_view_label(view))
                        .clicked()
                    {
                        state.pr_view = view;
                        state.pr_page = 0;
                        state.list_key.clear();
                    }
                }
            });
        if !state.saved_pr_views.is_empty() {
            egui::ComboBox::from_id_salt("pr_saved_views")
                .selected_text("Saved views")
                .show_ui(ui, |ui| {
                    for saved in state.saved_pr_views.clone() {
                        if ui.button(&saved.name).clicked() {
                            apply_saved_view(state, &saved);
                        }
                    }
                });
        }
        if components::button(ui, tokens, "Save view").clicked() {
            let name = format!(
                "{} · {}",
                pr_view_label(state.pr_view),
                if state.pr_search.trim().is_empty() {
                    "no search"
                } else {
                    state.pr_search.trim()
                }
            );
            let query = state.pr_search.clone();
            let view = state.pr_view;
            let repository_id = state.repository_scope.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service
                    .save_pr_view(&name, &query, view, repository_id.as_deref())
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast(format!("Saved view “{name}”")));
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let pager = PrPager {
                page: state.pr_page,
                page_size: state.pr_page_size.max(1),
                total: state.pr_total,
            };
            ui.add_enabled_ui(pager.next_enabled(), |ui| {
                if components::button(ui, tokens, "Next").clicked() {
                    state.pr_page += 1;
                    state.list_key.clear();
                }
            });
            if components::button(ui, tokens, "Previous").clicked() && pager.previous_enabled() {
                state.pr_page = state.pr_page.saturating_sub(1);
                state.list_key.clear();
            }
            ui.label(
                RichText::new(format!(
                    "{} total · page {}",
                    state.pr_total,
                    state.pr_page + 1
                ))
                .size(tokens.meta())
                .color(tokens.text_faint),
            );
        });
    });
    ui.horizontal_wrapped(|ui| {
        components::badge(ui, tokens, pr_view_label(state.pr_view), tokens.accent);
        if !state.pr_search.trim().is_empty() {
            components::badge(
                ui,
                tokens,
                &format!("search: {}", state.pr_search.trim()),
                tokens.info,
            );
        }
        if let Some(scope) = state.repository_scope.as_ref().and_then(|id| {
            state
                .bootstrap
                .repositories
                .iter()
                .find(|repo| &repo.id == id)
        }) {
            components::badge(ui, tokens, &scope.full_name, tokens.text_muted);
        }
        if matches!(state.pr_view, PrView::Mine | PrView::NeedsReview) {
            let viewer = state.bootstrap.settings.account_login.as_deref();
            let label = match state.pr_view {
                PrView::Mine => "Authored by",
                PrView::NeedsReview => "Requested from",
                _ => "",
            };
            ui.label(
                RichText::new(format!(
                    "{label} {}",
                    viewer.unwrap_or("(select an account in Settings)")
                ))
                .size(tokens.meta())
                .color(tokens.text_muted),
            );
        }
    });
    ui.add_space(4.0 * tokens.scale);
    if state.list.is_loading() && !state.list_last_good.is_empty() {
        components::loading(
            ui,
            tokens,
            "Refreshing cached pull requests — showing previous page",
        );
    }
    if let Some(message) = state.list.failed().map(str::to_string) {
        let mut retry = false;
        components::error_banner(ui, tokens, &message, &mut retry);
        if retry {
            request_pr_list(state, service, runtime, tx);
        }
    }
    let rows: Vec<PullRequest> = match &state.list {
        Load::Ready(rows) => rows.clone(),
        Load::Failed(_) | Load::Loading(_) | Load::Idle => state.list_last_good.clone(),
    };
    if state.list.is_loading() && state.list_last_good.is_empty() {
        components::loading(ui, tokens, "Loading pull requests from the local cache");
        return;
    }
    if rows.is_empty() {
        if state.list.is_ready() || state.list_last_good.is_empty() {
            let (title, message) = if state.pr_search.trim().is_empty()
                && state.pr_view == PrView::All
                && state.repository_scope.is_none()
            {
                (
                    "No pull requests cached",
                    "Synchronize a repository or switch to demo data to populate this list.",
                )
            } else {
                (
                    "No pull requests match this view",
                    "Adjust filters or clear the search to see cached pull requests.",
                )
            };
            components::empty_state(ui, tokens, title, message, None);
            if components::button(ui, tokens, "Clear filters").clicked() {
                state.pr_view = PrView::All;
                state.pr_search.clear();
                state.pr_page = 0;
                state.list_key.clear();
            }
        }
        return;
    }
    let panes = layout::panes(
        ui.ctx().screen_rect().width(),
        tokens.scale,
        state.rail_override,
    );
    let _ = panes;
    egui::ScrollArea::vertical()
        .id_salt("pr_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for pr in rows {
                let key = gitpilot_core::WorkKey::pr(&pr.repository_id, &pr.id);
                let selected = state.selected_key.as_ref() == Some(&key);
                let (status_icon, status_color) = match pr.check_state {
                    gitpilot_core::CheckState::Failure => (Some(Icon::Fail), tokens.danger),
                    gitpilot_core::CheckState::Pending => (Some(Icon::Wait), tokens.warning),
                    gitpilot_core::CheckState::Success => (Some(Icon::Ok), tokens.success),
                    _ => (Some(Icon::Wait), tokens.text_faint),
                };
                let meta = format!(
                    "{} · #{} · {} · {} · {}",
                    pr.repository_name,
                    pr.number,
                    pr.author,
                    pr.check_state.label(),
                    pr.review_state.label()
                );
                let trailing = components::short_time(pr.updated_at);
                let response = ui.push_id(navigation::work_key_id(&key), |ui| {
                    components::cluster_row(
                        ui,
                        tokens,
                        &pr.title,
                        &meta,
                        &trailing,
                        selected,
                        Some(Icon::Pr),
                        tokens.success,
                        status_icon,
                        status_color,
                    )
                });
                let response = response.inner;
                if response.clicked() {
                    state.selected_pr = Some(pr.id.clone());
                    state.pr_detail = None;
                    state.explanation = None;
                    state.review_run = None;
                    state.selected_detail = Load::Idle;
                    state.detail_last_good = None;
                    navigation::open_item(state, key, crate::state::DetailTab::Overview);
                }
                ui.add_space(4.0 * tokens.scale);
            }
        });
}

pub fn pr_view_label(view: PrView) -> &'static str {
    match view {
        PrView::All => "All open",
        PrView::Mine => "Authored by me",
        PrView::NeedsReview => "Requested from me",
        PrView::Blocked => "Blocked",
        PrView::CiFailing => "CI failing",
        PrView::Ready => "Approved & ready",
        PrView::Stale => "Stale",
        PrView::RecentlyMerged => "Recently merged",
        PrView::HighRisk => "High risk",
    }
}

pub fn apply_saved_view(state: &mut UiState, view: &gitpilot_core::SavedView) {
    state.pr_search = view.query.clone();
    if let Some(saved_view) = view.filters.get("view").map(|value| match value.as_str() {
        "mine" => PrView::Mine,
        "needs_review" => PrView::NeedsReview,
        "blocked" => PrView::Blocked,
        "ci_failing" => PrView::CiFailing,
        "ready" => PrView::Ready,
        "stale" => PrView::Stale,
        "recently_merged" => PrView::RecentlyMerged,
        "high_risk" => PrView::HighRisk,
        _ => PrView::All,
    }) {
        state.pr_view = saved_view;
    }
    if let Some(repository_id) = view.filters.get("repository_id")
        && !repository_id.is_empty()
        && state
            .bootstrap
            .repositories
            .iter()
            .any(|repo| &repo.id == repository_id)
    {
        state.repository_scope = Some(repository_id.clone());
    }
    state.pr_page = 0;
    state.list_key.clear();
}

#[cfg(test)]
mod work_list_tests {
    use super::*;
    use crate::state::{DetailTab, UiState};

    fn sample_state() -> UiState {
        let mut bootstrap = gitpilot_core::Bootstrap {
            settings: Default::default(),
            permissions: Default::default(),
            accounts: vec![],
            repositories: vec![],
            dashboard: Default::default(),
            notifications: vec![],
            providers: vec![],
            review_policy: Default::default(),
            stats: Default::default(),
            jobs: vec![],
            data_dir: String::new(),
            credential_store_available: false,
            demo_seeded: true,
            usage: Default::default(),
            routing: vec![],
            github_projects: vec![],
        };
        bootstrap.settings.account_login = Some("maya".into());
        UiState::from_bootstrap(bootstrap)
    }

    #[test]
    fn work_list_next_page_only_when_full_page_remains() {
        assert!(
            !PrPager {
                page: 0,
                page_size: 40,
                total: 40
            }
            .next_enabled()
        );
        assert!(
            PrPager {
                page: 0,
                page_size: 40,
                total: 41
            }
            .next_enabled()
        );
        assert!(
            PrPager {
                page: 1,
                page_size: 40,
                total: 81
            }
            .next_enabled()
        );
        assert!(
            !PrPager {
                page: 2,
                page_size: 40,
                total: 81
            }
            .next_enabled()
        );
        assert!(
            !PrPager {
                page: 0,
                page_size: 40,
                total: 0
            }
            .next_enabled()
        );
        assert!(
            !PrPager {
                page: 0,
                page_size: 40,
                total: 50
            }
            .previous_enabled()
        );
        assert!(
            PrPager {
                page: 1,
                page_size: 40,
                total: 50
            }
            .previous_enabled()
        );
    }

    #[test]
    fn work_list_filter_changes_reset_page_and_out_of_order_search_is_ignored() {
        let mut state = sample_state();
        state.pr_page = 3;
        state.pr_search = "one".into();
        let key_a = list_query_key(&build_query(&state));
        state.pr_page = 0;
        state.pr_search = "two".into();
        let key_b = list_query_key(&build_query(&state));
        assert_ne!(key_a, key_b);
        state.list_request_id = 2;
        state.list_request_key = key_b.clone();
        state.list = Load::Loading(2);
        // Late success for request 1 / key A must not apply.
        assert!(!crate::state::list_event_matches(&state, 1, &key_a));
        // Current request 2 / key B applies.
        assert!(crate::state::list_event_matches(&state, 2, &key_b));
        // A saved view resets page and applies its stored filters.
        let view = gitpilot_core::SavedView {
            id: "v1".into(),
            screen: "pull_requests".into(),
            name: "Blocked".into(),
            query: "tenant".into(),
            filters: [
                ("view".into(), "blocked".into()),
                ("repository_id".into(), "repo-0001".into()),
            ]
            .into_iter()
            .collect(),
            created_at: chrono::Utc::now(),
        };
        state.pr_page = 2;
        apply_saved_view(&mut state, &view);
        assert_eq!(state.pr_page, 0);
        assert_eq!(state.pr_view, PrView::Blocked);
        assert_eq!(state.pr_search, "tenant");
    }

    #[test]
    fn work_list_empty_success_is_stable_and_not_loading() {
        let state = sample_state();
        assert!(state.list.is_idle());
        let mut state = state;
        state.list = Load::Ready(vec![]);
        assert!(!state.list.is_loading());
        assert!(state.list.ready().is_some_and(Vec::is_empty));
    }

    #[test]
    fn work_list_live_issue_draft_does_not_retarget_on_demo_scope() {
        let mut state = sample_state();
        state.bootstrap.repositories = vec![
            crate::screens::issues::test_repo(
                "live-repo",
                "acme/live",
                gitpilot_core::DataOrigin::GitHub,
            ),
            crate::screens::issues::test_repo(
                "demo-repo",
                "acme/demo",
                gitpilot_core::DataOrigin::Demo,
            ),
        ];
        state.issue_title = "Draft live issue".into();
        state.issue_repository = Some("live-repo".into());
        state.issue_composer_open = true;
        state.issue_composer_target = Some("live-repo".into());
        // Switching scope to a demo repository keeps the draft text but must
        // not silently retarget the live destination.
        state.repository_scope = Some("demo-repo".into());
        assert_eq!(
            crate::screens::issues::resolve_composer_target(&state),
            Some("live-repo".into())
        );
        assert!(crate::screens::issues::composer_target_is_live(&state));
        assert_eq!(state.repository_scope.as_deref(), Some("demo-repo"));
        assert_eq!(state.issue_title, "Draft live issue");
        let _ = DetailTab::Overview;
    }
}
