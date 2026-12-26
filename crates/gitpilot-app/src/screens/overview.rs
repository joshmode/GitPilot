//! Needs attention: grouped, scoped queue over cached work with one inspector.

use crate::components;
use crate::icons::{self, Icon};
use crate::layout;
use crate::navigation;
use crate::screens::inspector;
use crate::state::{DetailTab, Load, QueueTab, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, AttentionSnapshot, Group, QueueRow, WorkKey, WorkKind};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn grouped_rows(visible: &[QueueRow]) -> Vec<(Group, Vec<QueueRow>)> {
    Group::ALL
        .into_iter()
        .filter_map(|group| {
            let rows: Vec<QueueRow> = visible
                .iter()
                .filter(|row| row.group == group)
                .cloned()
                .collect();
            (!rows.is_empty()).then_some((group, rows))
        })
        .collect()
}

/// Empty-state copy that never turns an unavailable source into an all-clear.
pub fn empty_state_copy(
    snapshot: Option<&AttentionSnapshot>,
    filtered_empty: bool,
    last_sync: Option<chrono::DateTime<chrono::Utc>>,
    has_repositories: bool,
) -> (String, String) {
    if !has_repositories {
        return (
            "No repositories connected".into(),
            "Connect GitHub in Setup or explore the demo workspace to cache work.".into(),
        );
    }
    if filtered_empty {
        return (
            "No matching work".into(),
            "Clear filters or search to see the scoped cache.".into(),
        );
    }
    match snapshot {
        Some(snapshot) => {
            if snapshot.partial || !snapshot.source_gaps.is_empty() {
                (
                    "No verified work in cached data".into(),
                    "Some check or review sources are unavailable; this is not an all-clear."
                        .into(),
                )
            } else {
                (
                    "Nothing needs attention in cached work".into(),
                    last_sync
                        .map(|time| format!("Last synced {}.", components::short_time(time)))
                        .unwrap_or_else(|| "Repository freshness is unknown.".into()),
                )
            }
        }
        None => (
            "Work has not been loaded".into(),
            "Refresh to read the local cache.".into(),
        ),
    }
}

pub fn group_icon(group: Group) -> Icon {
    match group {
        Group::Blocked => Icon::Stop,
        Group::AwaitingReview => Icon::Review,
        Group::Stale => Icon::Wait,
        Group::Unassigned => Icon::Person,
    }
}

pub fn group_color(tokens: &Tokens, group: Group) -> eframe::egui::Color32 {
    match group {
        Group::Blocked => tokens.danger,
        Group::AwaitingReview => tokens.warning,
        Group::Stale => tokens.lavender,
        Group::Unassigned => tokens.info,
    }
}

pub fn request_attention(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let request_id = state.next_request();
    let scope = state.repository_scope.clone();
    state.queue_request_id = request_id;
    state.queue_request_scope = scope.clone();
    state.queue = Load::Loading(request_id);
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service
            .attention(scope.as_deref(), chrono::Utc::now())
            .await
        {
            Ok(snapshot) => {
                let _ = tx.send(UiEvent::AttentionLoaded {
                    request_id,
                    repository_id: scope,
                    snapshot: Box::new(snapshot),
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::AttentionFailed {
                    request_id,
                    repository_id: scope,
                    message: error.user_message(),
                });
            }
        }
    });
}

fn tab_button(ui: &mut egui::Ui, tokens: &Tokens, label: &str, selected: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), tokens.font_small(), tokens.text);
    let width = galley.size().x + 8.0 * tokens.scale;
    let height = tokens.hit_height() + 6.0 * tokens.scale;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x, rect.max.y - 2.0 * tokens.scale),
                rect.max,
            ),
            egui::CornerRadius::same(1),
            tokens.action,
        );
    }
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        if selected {
            tokens.text
        } else {
            tokens.text_faint
        },
    );
    components::paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, label)
    });
    response.clicked()
}

pub fn show(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let ctx_width = ui.ctx().screen_rect().width();
    let panes = layout::panes(ctx_width, tokens.scale, state.rail_override);
    let wide_inspector = panes.inspector.is_some() && !panes.separate_detail;
    let has_repositories = !state.bootstrap.repositories.is_empty();
    let snapshot_owned = match &state.queue {
        Load::Ready(snapshot) => Some(snapshot.clone()),
        Load::Loading(_) | Load::Failed(_) | Load::Idle => state.queue_last_good.clone(),
    };
    let queue_loading = state.queue.is_loading();
    let queue_failed = state.queue.failed().map(str::to_string);
    let retry_requested = false;
    let _ = retry_requested;

    if let Some(snapshot) = snapshot_owned {
        let visible = navigation::filter_queue(
            &snapshot,
            state.queue_tab,
            state.queue_filter,
            &state.queue_search,
        );
        let visible_keys: Vec<WorkKey> = visible.iter().map(|row| row.key.clone()).collect();
        let changed_selection =
            navigation::ensure_visible_selection(&mut state.selected_key, &visible, wide_inspector);
        let _ = changed_selection;
        if wide_inspector
            && let Some(key) = state.selected_key.clone()
            && key.kind == WorkKind::Pr
            && state.selected_detail.is_idle()
        {
            inspector::request_detail(state, service, runtime, tx, &key);
        }
        // Handle arrow/enter navigation before rendering so focus follows the
        // selection in the same frame.
        let editing = ui.ctx().wants_keyboard_input();
        if !editing {
            let mut delta = 0;
            ui.ctx().input(|input| {
                if input.key_pressed(egui::Key::ArrowDown) {
                    delta = 1;
                } else if input.key_pressed(egui::Key::ArrowUp) {
                    delta = -1;
                }
            });
            if delta != 0
                && let Some(next) =
                    navigation::move_selection(&visible, state.selected_key.as_ref(), delta)
            {
                state.selected_key = Some(next.clone());
                state.selected_detail = Load::Idle;
                state.detail_last_good = None;
                if wide_inspector {
                    inspector::request_detail(state, service, runtime, tx, &next);
                }
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Enter))
                && !state.detail_open
                && let Some(key) = state.selected_key.clone()
            {
                navigation::open_item(state, key, DetailTab::Overview);
            }
        }

        // Header: title + visible count, then Filter control.
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Needs attention")
                    .size(tokens.page())
                    .strong()
                    .color(tokens.text),
            );
            components::badge(ui, tokens, &visible.len().to_string(), tokens.text_muted);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::button(ui, tokens, "Refresh").clicked() {
                    request_attention(state, service, runtime, tx);
                }
                egui::ComboBox::from_id_salt("queue_filter")
                    .selected_text(state.queue_filter.map(Group::label).unwrap_or("Filter"))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.queue_filter.is_none(), "All groups")
                            .clicked()
                        {
                            state.queue_filter = None;
                        }
                        for group in Group::ALL {
                            if ui
                                .selectable_label(state.queue_filter == Some(group), group.label())
                                .clicked()
                            {
                                state.queue_filter = Some(group);
                            }
                        }
                    });
                if let Some(active) = state.queue_filter {
                    components::badge(ui, tokens, active.label(), tokens.accent);
                    if components::text_button(ui, tokens, "Clear").clicked() {
                        state.queue_filter = None;
                    }
                }
            });
        });
        ui.add_space(6.0 * tokens.scale);
        // Tabs
        ui.horizontal(|ui| {
            for tab in [QueueTab::AllWork, QueueTab::PullRequests, QueueTab::Issues] {
                if tab_button(ui, tokens, tab.label(), state.queue_tab == tab) {
                    state.queue_tab = tab;
                    state.selected_detail = Load::Idle;
                    state.detail_last_good = None;
                }
            }
        });
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut state.queue_search)
                    .id(egui::Id::new("active_filter"))
                    .hint_text("Filter title, #number, author or repository")
                    .desired_width((320.0 * tokens.scale).min(ui.available_width() - 120.0)),
            );
            if state.request_filter_focus {
                response.request_focus();
                state.request_filter_focus = false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !snapshot.partial && snapshot_gaps_empty(&snapshot) {
                    ui.label(
                        RichText::new(format!("{} scoped item(s)", snapshot.total()))
                            .size(tokens.meta())
                            .color(tokens.text_faint),
                    );
                }
            });
        });
        ui.add_space(4.0 * tokens.scale);
        if queue_loading && state.queue_last_good.is_some() {
            components::loading(
                ui,
                tokens,
                "Refreshing cached work — showing previous snapshot",
            );
        }
        if let Some(message) = queue_failed.clone() {
            let mut retry = false;
            components::error_banner(
                ui,
                tokens,
                &format!("Refresh failed: {message}"),
                &mut retry,
            );
            if retry {
                request_attention(state, service, runtime, tx);
            }
        }
        if snapshot.partial || !snapshot.source_gaps.is_empty() {
            components::inset(tokens).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    icons::draw(ui, Icon::Fail, 16.0 * tokens.scale, tokens.warning);
                    ui.label(
                        RichText::new(
                            "Partial coverage — unavailable sources are not counted as clear.",
                        )
                        .size(tokens.meta())
                        .color(tokens.warning),
                    );
                });
                if snapshot.source_gaps.is_empty() {
                    ui.label(
                        RichText::new("Some included repositories have never completed a sync.")
                            .size(tokens.meta())
                            .color(tokens.text_muted),
                    );
                }
                for gap in snapshot.source_gaps.iter().take(3) {
                    ui.label(
                        RichText::new(gap.message())
                            .size(tokens.micro())
                            .color(tokens.text_muted),
                    );
                }
                if snapshot.source_gaps.len() > 3 {
                    ui.label(
                        RichText::new(format!(
                            "and {} more source gap(s)",
                            snapshot.source_gaps.len() - 3
                        ))
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                    );
                }
            });
            ui.add_space(6.0 * tokens.scale);
        }
        if visible.is_empty() {
            let (title, message) = empty_state_copy(
                Some(&snapshot),
                !snapshot.rows.is_empty(),
                state.bootstrap.dashboard.last_synced_at,
                has_repositories,
            );
            let mut clear = false;
            {
                let mut action = false;
                let _ = &mut action;
                components::empty_state(
                    ui,
                    tokens,
                    &title,
                    &message,
                    if !snapshot.rows.is_empty() {
                        Some(("Clear filters", &mut clear))
                    } else {
                        None
                    },
                );
            }
            if clear {
                state.queue_tab = QueueTab::AllWork;
                state.queue_filter = None;
                state.queue_search.clear();
            }
            if !has_repositories && components::button(ui, tokens, "Open Setup").clicked() {
                state.screen = crate::nav::Screen::Onboarding;
            }
            return;
        }

        let total_width = ui.available_width();
        let inspector_width = if wide_inspector {
            panes.inspector.unwrap_or(0.0)
        } else {
            0.0
        };
        let gap = 16.0 * tokens.scale;
        let left_width = if wide_inspector {
            (total_width - inspector_width - gap).max(220.0)
        } else {
            total_width
        };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_width, ui.available_height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    let mut scroll = egui::ScrollArea::vertical().id_salt("queue_list");
                    if state.list_scroll_offset > 0.0 {
                        scroll = scroll.vertical_scroll_offset(state.list_scroll_offset);
                    }
                    let output = scroll.show(ui, |ui| {
                        for (group, rows) in grouped_rows(&visible) {
                            ui.add_space(8.0 * tokens.scale);
                            ui.horizontal(|ui| {
                                icons::draw(
                                    ui,
                                    group_icon(group),
                                    17.0 * tokens.scale,
                                    group_color(tokens, group),
                                );
                                ui.label(
                                    RichText::new(group.label())
                                        .size(tokens.headline())
                                        .strong()
                                        .color(tokens.text),
                                );
                                ui.label(
                                    RichText::new(rows.len().to_string())
                                        .size(tokens.meta())
                                        .color(tokens.text_faint),
                                );
                            });
                            ui.add_space(2.0 * tokens.scale);
                            for row in rows {
                                let selected = state.selected_key.as_ref() == Some(&row.key);
                                let primary_reason = row.reasons.first().copied();
                                let (status_icon, status_color) = primary_reason
                                    .map(|reason| {
                                        let (icon, _) = inspector::reason_icon(reason);
                                        (icon, inspector::reason_color(tokens, reason))
                                    })
                                    .map(|(icon, color)| (Some(icon), color))
                                    .unwrap_or((None, tokens.text_faint));
                                let mut meta_parts = vec![
                                    row.repository_name.clone(),
                                    format!("#{}", row.number),
                                    row.author.clone(),
                                ];
                                for reason in &row.reasons {
                                    meta_parts.push(reason.label().to_string());
                                }
                                if let Some(requested) = row.review_request_label() {
                                    meta_parts.push(requested);
                                }
                                let trailing = components::short_time(row.updated_at);
                                let key_id = navigation::work_key_id(&row.key);
                                let is_restore = state.restore_focus_id.as_deref() == Some(key_id.as_str());
                                let (row_icon, row_color) = if row.key.kind == WorkKind::Pr {
                                    (Icon::Pr, tokens.success)
                                } else {
                                    (Icon::Issue, tokens.info)
                                };
                                let mut clicked = false;
                                let mut response_id = None;
                                ui.push_id(&key_id, |ui| {
                                    let response = components::cluster_row(
                                        ui,
                                        tokens,
                                        &row.title,
                                        &meta_parts.join(" · "),
                                        &trailing,
                                        selected,
                                        Some(row_icon),
                                        row_color,
                                        status_icon,
                                        status_color,
                                    );
                                    clicked = response.clicked();
                                    response_id = Some(response.id);
                                    if is_restore {
                                        response.scroll_to_me(Some(Align::Center));
                                    }
                                });
                                if is_restore {
                                    if let Some(id) = response_id {
                                        ui.ctx().memory_mut(|memory| memory.request_focus(id));
                                    }
                                    state.restore_focus_id = None;
                                }
                                if clicked {
                                    inspector::select_key(
                                        state,
                                        &row.key,
                                        service,
                                        runtime,
                                        tx,
                                    );
                                    if !wide_inspector {
                                        // Narrow layouts open detail in place.
                                        navigation::open_item(
                                            state,
                                            row.key.clone(),
                                            DetailTab::Overview,
                                        );
                                    }
                                }
                                ui.add_space(4.0 * tokens.scale);
                            }
                        }
                        components::divider(ui, tokens);
                        ui.label(
                            RichText::new(format!(
                                "{} scoped item(s) · rail count reflects scope before temporary filters",
                                snapshot.total()
                            ))
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                        );
                    });
                    state.list_scroll_offset = output.state.offset.y;
                },
            );
            if wide_inspector {
                ui.add_space(gap);
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(inspector_width, ui.available_height()),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        inspector::show_inspector(
                            ui,
                            state,
                            tokens,
                            service,
                            runtime,
                            tx,
                            &snapshot,
                            &visible_keys,
                        );
                    },
                );
            }
        });
    } else {
        // No snapshot yet: explicit loading, error or never-connected states.
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Needs attention")
                    .size(tokens.page())
                    .strong()
                    .color(tokens.text),
            );
        });
        ui.add_space(10.0 * tokens.scale);
        if !has_repositories {
            let mut open_setup = false;
            components::empty_state(
                ui,
                tokens,
                "No repositories connected",
                "Connect GitHub in Setup or explore the demo workspace to cache work.",
                Some(("Open Setup", &mut open_setup)),
            );
            if open_setup {
                state.screen = crate::nav::Screen::Onboarding;
            }
        } else if let Some(message) = queue_failed {
            let mut retry = false;
            components::error_banner(
                ui,
                tokens,
                &format!("Could not load attention queue: {message}"),
                &mut retry,
            );
            if retry {
                request_attention(state, service, runtime, tx);
            }
        } else if queue_loading || state.queue.is_idle() {
            components::loading(ui, tokens, "Loading scoped work from the local cache");
        } else {
            let (title, message) = empty_state_copy(None, false, None, has_repositories);
            components::empty_state(ui, tokens, &title, &message, None);
        }
    }
}

fn snapshot_gaps_empty(snapshot: &AttentionSnapshot) -> bool {
    snapshot.source_gaps.is_empty() && snapshot.gaps.is_empty()
}

#[cfg(test)]
mod queue_ui_tests {
    use super::*;
    use gitpilot_core::{DataOrigin, Observation, Reason, SourceGap};

    fn row(number: i64, group: Group, kind: WorkKind, title: &str) -> QueueRow {
        QueueRow {
            key: WorkKey {
                kind,
                repository_id: "repo-0001".into(),
                object_id: format!("obj-{number}"),
            },
            group,
            reasons: vec![Reason::CheckFailure],
            title: title.into(),
            number,
            author: "maya".into(),
            updated_at: chrono::Utc::now(),
            origin: DataOrigin::Demo,
            repository_name: "acme/control-plane".into(),
            draft: false,
            requested_reviewers: vec![],
            assignees: vec![],
            milestone: None,
            body: String::new(),
            observation: Observation::verified(),
            html_url: String::new(),
        }
    }

    #[test]
    fn queue_ui_hidden_empty_groups_are_omitted() {
        let visible = vec![
            row(412, Group::Blocked, WorkKind::Pr, "Blocked item"),
            row(651, Group::Unassigned, WorkKind::Issue, "Unassigned item"),
        ];
        let groups = grouped_rows(&visible);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, Group::Blocked);
        assert_eq!(groups[1].0, Group::Unassigned);
        assert!(groups.iter().all(|(_, rows)| !rows.is_empty()));
        assert!(
            groups
                .iter()
                .all(|(group, _)| *group != Group::AwaitingReview && *group != Group::Stale)
        );
    }

    #[test]
    fn queue_ui_failed_or_partial_source_never_renders_all_clear() {
        let partial = AttentionSnapshot {
            rows: vec![],
            repository_freshness: Default::default(),
            source_gaps: vec![SourceGap {
                repository_id: "repo-0001".into(),
                repository_name: "acme/control-plane".into(),
                pr_id: "pr-412".into(),
                number: 412,
                title: "Probe".into(),
                head_sha: "abc".into(),
                missing_checks: true,
                missing_reviews: false,
                last_success_at: None,
                last_attempt_at: None,
            }],
            gaps: vec!["checks unavailable".into()],
            partial: true,
        };
        let (title, message) = empty_state_copy(Some(&partial), false, None, true);
        assert_ne!(title, "Nothing needs attention in cached work");
        assert!(message.contains("not an all-clear"));
        let failed = AttentionSnapshot {
            rows: vec![],
            partial: true,
            source_gaps: partial.source_gaps.clone(),
            gaps: partial.gaps.clone(),
            ..Default::default()
        };
        let (title, message) = empty_state_copy(Some(&failed), false, None, true);
        assert_ne!(title, "Nothing needs attention in cached work");
        assert!(message.contains("not an all-clear"));
        // Clean empty snapshot still gets the deliberate empty copy.
        let clean = AttentionSnapshot {
            rows: vec![],
            partial: false,
            ..Default::default()
        };
        let (title, _) = empty_state_copy(Some(&clean), false, Some(chrono::Utc::now()), true);
        assert_eq!(title, "Nothing needs attention in cached work");
        // Filter intersection empty gets its own copy.
        let (title, _) = empty_state_copy(Some(&clean), true, Some(chrono::Utc::now()), true);
        assert_eq!(title, "No matching work");
        // Never connected is explicit.
        let (title, _) = empty_state_copy(Some(&clean), false, None, false);
        assert_eq!(title, "No repositories connected");
    }
}
