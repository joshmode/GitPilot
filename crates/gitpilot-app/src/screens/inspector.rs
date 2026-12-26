//! One inspector rendered from the selected work key. It shows why an item
//! needs attention, directs to the exact evidence tab, and keeps source gaps
//! and prior observations visibly separate from current signals.

use crate::components;
use crate::icons::Icon;
use crate::navigation;
use crate::state::{DetailTab, Load, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{
    AppService, AttentionSnapshot, CheckState, Group, Reason, ReviewState, WorkKey, WorkKind,
};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn request_detail(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
    key: &WorkKey,
) {
    let request_id = state.next_request();
    state.detail_request_id = request_id;
    state.selected_detail = Load::Loading(request_id);
    state.recommendations = Load::Loading(request_id);
    if key.kind != WorkKind::Pr {
        state.selected_detail = Load::Idle;
        state.recommendations = Load::Idle;
        return;
    }
    let pr_id = key.object_id.clone();
    let key_clone = key.clone();
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service.pr_detail(&pr_id).await {
            Ok(detail) => {
                let _ = tx.send(UiEvent::DetailLoaded {
                    request_id,
                    key: key_clone.clone(),
                    detail: Box::new(detail),
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::DetailFailed {
                    request_id,
                    key: key_clone.clone(),
                    message: error.user_message(),
                });
            }
        }
        match service.reviewer_recommendations(&pr_id).await {
            Ok(rows) => {
                let _ = tx.send(UiEvent::RecommendationsLoaded {
                    request_id,
                    key: key_clone,
                    rows,
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::RecommendationsFailed {
                    request_id,
                    key: key_clone,
                    message: error.user_message(),
                });
            }
        }
    });
}

pub fn reason_icon(reason: Reason) -> (Icon, Group) {
    match reason {
        Reason::CheckFailure => (Icon::Fail, Group::Blocked),
        Reason::Conflict => (Icon::Fail, Group::Blocked),
        Reason::BlockedMerge => (Icon::Stop, Group::Blocked),
        Reason::ChangesRequested => (Icon::Review, Group::Blocked),
        Reason::ReviewPending => (Icon::Review, Group::AwaitingReview),
        Reason::Stale => (Icon::Wait, Group::Stale),
        Reason::Unassigned => (Icon::Person, Group::Unassigned),
    }
}

pub fn reason_color(tokens: &Tokens, reason: Reason) -> eframe::egui::Color32 {
    match reason {
        Reason::CheckFailure | Reason::Conflict | Reason::ChangesRequested => tokens.danger,
        Reason::BlockedMerge => tokens.warning,
        Reason::ReviewPending => tokens.warning,
        Reason::Stale => tokens.lavender,
        Reason::Unassigned => tokens.info,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_inspector(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
    snapshot: &AttentionSnapshot,
    visible_keys: &[WorkKey],
) {
    let Some(key) = state.selected_key.clone() else {
        components::wrapped_text(
            ui,
            tokens,
            "Select an item to see why it needs attention.",
            tokens.font_body(),
            tokens.text_muted,
            ui.available_width(),
        );
        return;
    };
    let Some(row) = snapshot.rows.iter().find(|row| row.key == key).cloned() else {
        components::wrapped_text(
            ui,
            tokens,
            "The selected item is no longer in this scoped snapshot. Choose another row or refresh.",
            tokens.font_body(),
            tokens.text_muted,
            ui.available_width(),
        );
        return;
    };
    egui::ScrollArea::vertical()
        .id_salt("inspector_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon, _) = if row.key.kind == WorkKind::Pr {
                    (Icon::Pr, Group::Blocked)
                } else {
                    (Icon::Issue, Group::Unassigned)
                };
                components::status_with_icon(
                    ui,
                    tokens,
                    icon,
                    &format!("{} #{}", row.repository_name, row.number),
                    if row.key.kind == WorkKind::Pr {
                        tokens.success
                    } else {
                        tokens.info
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let index = visible_keys
                        .iter()
                        .position(|candidate| candidate == &row.key);
                    if components::icon_button(ui, tokens, Icon::Down, "Next item", false).clicked()
                        && let Some(key) =
                            navigation::move_selection_from_keys(visible_keys, index, 1)
                    {
                        select_key(state, &key, service, runtime, tx);
                    }
                    if components::icon_button(ui, tokens, Icon::Up, "Previous item", false)
                        .clicked()
                        && let Some(key) =
                            navigation::move_selection_from_keys(visible_keys, index, -1)
                    {
                        select_key(state, &key, service, runtime, tx);
                    }
                });
            });
            ui.add_space(6.0 * tokens.scale);
            ui.label(
                RichText::new(&row.title)
                    .size(tokens.detail())
                    .strong()
                    .color(tokens.text),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · updated {}",
                        row.author,
                        components::short_time(row.updated_at)
                    ))
                    .size(tokens.meta())
                    .color(tokens.text_muted),
                );
                components::origin_badge(ui, tokens, row.origin.clone());
                if row.draft {
                    components::badge(ui, tokens, "Draft", tokens.text_muted);
                }
            });
            if row.key.kind == WorkKind::Pr {
                let detail = matched_detail(state, &row.key);
                if let Some(detail) = detail {
                    let pr = &detail.pull_request;
                    ui.horizontal_wrapped(|ui| {
                        components::status_with_icon(
                            ui,
                            tokens,
                            Icon::Branch,
                            &format!("{} → {}", pr.head_ref, pr.base_ref),
                            tokens.text_faint,
                        );
                        ui.label(
                            RichText::new(format!("+{} −{}", pr.additions, pr.deletions))
                                .size(tokens.meta())
                                .color(tokens.success),
                        );
                    });
                }
                ui.add_space(8.0 * tokens.scale);
                if components::primary_button(ui, tokens, "Inspect changes").clicked() {
                    navigation::open_item(state, row.key.clone(), DetailTab::Files);
                }
                ui.add_space(8.0 * tokens.scale);
                show_pr_reasons(ui, state, tokens, &row, &row.key);
                show_pr_checks(ui, state, tokens, &row);
                show_pr_review(ui, state, tokens, &row);
                if let Some(detail) = matched_detail(state, &row.key) {
                    show_pr_meta(ui, tokens, detail);
                }
                // Source availability and prior evidence are separate from
                // current counts.
                show_gap(ui, state, tokens, &row);
            } else {
                ui.add_space(8.0 * tokens.scale);
                if components::primary_button(ui, tokens, "Open issue").clicked() {
                    navigation::open_item(state, row.key.clone(), DetailTab::Overview);
                }
                ui.add_space(8.0 * tokens.scale);
                components::divider(ui, tokens);
                if !row.body.trim().is_empty() {
                    components::wrapped_text(
                        ui,
                        tokens,
                        &row.body,
                        tokens.font_body(),
                        tokens.text_muted,
                        ui.available_width(),
                    );
                    ui.add_space(8.0 * tokens.scale);
                }
                meta_pair(ui, tokens, "Author", &row.author);
                meta_pair(
                    ui,
                    tokens,
                    "Assignee",
                    &if row.assignees.is_empty() {
                        "Unassigned".into()
                    } else {
                        row.assignees.join(", ")
                    },
                );
                meta_pair(
                    ui,
                    tokens,
                    "Milestone",
                    row.milestone.as_deref().unwrap_or("None"),
                );
                meta_pair(
                    ui,
                    tokens,
                    "Updated",
                    &components::short_time(row.updated_at),
                );
            }
        });
}

fn matched_detail<'a>(state: &'a UiState, key: &WorkKey) -> Option<&'a gitpilot_core::PrDetail> {
    match &state.selected_detail {
        Load::Ready(detail) if detail.pull_request.id == key.object_id => Some(detail),
        _ => state
            .detail_last_good
            .as_deref()
            .filter(|detail| detail.pull_request.id == key.object_id),
    }
}

fn meta_pair(ui: &mut egui::Ui, tokens: &Tokens, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .size(tokens.meta())
                .color(tokens.text_faint),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(tokens.small()).color(tokens.text));
        });
    });
    ui.add_space(4.0 * tokens.scale);
}

fn show_pr_reasons(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    row: &gitpilot_core::QueueRow,
    key: &WorkKey,
) {
    components::divider(ui, tokens);
    ui.label(
        RichText::new("Why it needs attention")
            .size(tokens.headline())
            .strong()
            .color(tokens.text),
    );
    for reason in &row.reasons {
        let (icon, _) = reason_icon(*reason);
        let color = reason_color(tokens, *reason);
        ui.horizontal_wrapped(|ui| {
            components::status_with_icon(ui, tokens, icon, reason.label(), color);
            if row.review_request_label().is_some() && matches!(reason, Reason::ReviewPending) {
                ui.label(
                    RichText::new(row.review_request_label().unwrap_or_default())
                        .size(tokens.meta())
                        .color(tokens.text_muted),
                );
            }
        });
        match reason {
            Reason::CheckFailure => {
                if components::text_button(ui, tokens, "View checks →").clicked() {
                    navigation::open_item(state, key.clone(), DetailTab::Checks);
                }
            }
            Reason::ChangesRequested | Reason::ReviewPending => {
                if components::text_button(ui, tokens, "Discussion →").clicked() {
                    navigation::open_item(state, key.clone(), DetailTab::Discussion);
                }
            }
            Reason::Conflict | Reason::BlockedMerge => {
                if components::text_button(ui, tokens, "Inspect changes →").clicked() {
                    navigation::open_item(state, key.clone(), DetailTab::Files);
                }
            }
            _ => {}
        }
    }
}

fn show_pr_checks(
    ui: &mut egui::Ui,
    state: &UiState,
    tokens: &Tokens,
    row: &gitpilot_core::QueueRow,
) {
    components::divider(ui, tokens);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Checks")
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(if row.observation.checks_known {
                    "observed"
                } else {
                    "unavailable"
                })
                .size(tokens.micro())
                .color(if row.observation.checks_known {
                    tokens.text_faint
                } else {
                    tokens.warning
                }),
            );
        });
    });
    if !row.observation.checks_known {
        components::wrapped_text(
            ui,
            tokens,
            "Check results are unavailable for this head. Unverified checks are not counted as passing or failing.",
            tokens.font_meta(),
            tokens.warning,
            ui.available_width(),
        );
        return;
    }
    let checks = matched_detail(state, &row.key)
        .map(|detail| {
            detail
                .checks
                .iter()
                .filter(|check| check.commit_sha == detail.pull_request.head_sha)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if checks.is_empty() {
        if state.selected_detail.is_loading() {
            components::loading(ui, tokens, "Loading checks from cache");
        } else if let Some(detail) = matched_detail(state, &row.key) {
            let older = detail
                .checks
                .iter()
                .filter(|check| check.commit_sha != detail.pull_request.head_sha)
                .count();
            components::wrapped_text(
                ui,
                tokens,
                &if detail.pull_request.check_state == CheckState::Missing {
                    format!(
                        "No check runs were reported for this head{}.",
                        if older > 0 {
                            format!(" ({older} older-head run(s) disclosed separately)")
                        } else {
                            String::new()
                        }
                    )
                } else {
                    "Check evidence is not loaded yet.".into()
                },
                tokens.font_meta(),
                tokens.text_muted,
                ui.available_width(),
            );
        }
    } else {
        for check in checks.iter().take(4) {
            let (icon, color) = match check.state {
                CheckState::Success => (Icon::Ok, tokens.success),
                CheckState::Failure => (Icon::Fail, tokens.danger),
                CheckState::Pending => (Icon::Wait, tokens.warning),
                CheckState::Neutral => (Icon::Circle, tokens.info),
                CheckState::Missing => (Icon::Wait, tokens.text_faint),
            };
            components::status_with_icon(ui, tokens, icon, &check.name, color);
        }
    }
    if let Some(detail) = matched_detail(state, &row.key) {
        let older = detail
            .checks
            .iter()
            .filter(|check| check.commit_sha != detail.pull_request.head_sha)
            .count();
        if older > 0 {
            ui.label(
                RichText::new(format!(
                    "{older} check run(s) from an older head are disclosed separately"
                ))
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
        }
    }
}

fn show_pr_review(
    ui: &mut egui::Ui,
    state: &UiState,
    tokens: &Tokens,
    row: &gitpilot_core::QueueRow,
) {
    components::divider(ui, tokens);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Review")
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(label) = row.review_request_label() {
                ui.label(
                    RichText::new(label)
                        .size(tokens.micro())
                        .color(tokens.warning),
                );
            }
        });
    });
    if !row.observation.reviews_known {
        components::wrapped_text(
            ui,
            tokens,
            "Review data is unavailable for this head. No review conclusion is inferred.",
            tokens.font_meta(),
            tokens.warning,
            ui.available_width(),
        );
        return;
    }
    let (label, color) = match matched_detail(state, &row.key)
        .map(|detail| detail.pull_request.review_state)
        .unwrap_or(ReviewState::Pending)
    {
        ReviewState::Approved => ("Approved", tokens.success),
        ReviewState::ChangesRequested => ("Changes requested", tokens.danger),
        ReviewState::Pending => ("Review pending", tokens.warning),
        ReviewState::None => ("No human review", tokens.text_muted),
    };
    components::status_with_icon(ui, tokens, Icon::Review, label, color);
    if let Some(detail) = matched_detail(state, &row.key)
        && let Some(comment) = detail
            .comments
            .iter()
            .find(|comment| {
                comment.state.is_none() || comment.state.as_deref() != Some("COMMENTED")
            })
            .or_else(|| detail.comments.first())
    {
        components::wrapped_text(
            ui,
            tokens,
            &format!("{}: {}", comment.author, comment.body),
            tokens.font_meta(),
            tokens.text_muted,
            ui.available_width(),
        );
    }
}

fn show_pr_meta(ui: &mut egui::Ui, tokens: &Tokens, detail: &gitpilot_core::PrDetail) {
    let pr = &detail.pull_request;
    components::divider(ui, tokens);
    meta_pair(
        ui,
        tokens,
        "Assignees",
        &if pr.assignees.is_empty() {
            "Unassigned".into()
        } else {
            pr.assignees.join(", ")
        },
    );
    meta_pair(
        ui,
        tokens,
        "Milestone",
        pr.milestone.as_deref().unwrap_or("None"),
    );
    if !pr.labels.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for label in &pr.labels {
                components::tag(ui, tokens, label);
            }
        });
    }
    if !detail.merge_readiness.is_empty() {
        components::divider(ui, tokens);
        ui.label(
            RichText::new("Readiness")
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        for statement in detail.merge_readiness.iter().take(4) {
            ui.horizontal_wrapped(|ui| {
                components::evidence_chip(ui, tokens, statement.kind, None);
                ui.label(
                    RichText::new(&statement.text)
                        .size(tokens.meta())
                        .color(tokens.text_muted),
                );
            });
        }
    }
}

fn show_gap(ui: &mut egui::Ui, state: &UiState, tokens: &Tokens, row: &gitpilot_core::QueueRow) {
    if row.observation.is_complete() {
        return;
    }
    components::divider(ui, tokens);
    ui.label(
        RichText::new("Source availability")
            .size(tokens.headline())
            .strong()
            .color(tokens.text),
    );
    let mut missing = Vec::new();
    if !row.observation.checks_known {
        missing.push("checks");
    }
    if !row.observation.reviews_known {
        missing.push("reviews");
    }
    components::wrapped_text(
        ui,
        tokens,
        &format!(
            "{} unavailable for this head. Current counts exclude unverified reasons.",
            missing.join(" and ")
        ),
        tokens.font_meta(),
        tokens.warning,
        ui.available_width(),
    );
    if let Some(detail) = matched_detail(state, &row.key) {
        let prior: Vec<_> = detail
            .observations
            .iter()
            .filter(|record| {
                record.head_sha == detail.pull_request.head_sha && record.last_success_at.is_some()
            })
            .collect();
        for record in prior {
            if let Some(at) = record.last_success_at {
                ui.label(
                    RichText::new(format!(
                        "Prior {} evidence: {} · observed {} · head {}",
                        record.source,
                        record.summary.as_deref().unwrap_or("unknown"),
                        at.to_rfc3339(),
                        record.head_sha.chars().take(8).collect::<String>()
                    ))
                    .size(tokens.micro())
                    .color(tokens.text_faint),
                );
            }
        }
    }
}

pub fn select_key(
    state: &mut UiState,
    key: &WorkKey,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    if state.selected_key.as_ref() == Some(key) {
        return;
    }
    state.selected_key = Some(key.clone());
    state.selected_detail = Load::Idle;
    state.detail_last_good = None;
    state.recommendations = Load::Idle;
    request_detail(state, service, runtime, tx, key);
}

pub fn request_issue_detail(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
    key: &WorkKey,
) {
    let request_id = state.next_request();
    state.issue_detail_request_id = request_id;
    state.issue_detail = Load::Loading(request_id);
    let key_clone = key.clone();
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service
            .store
            .issues(Some(&key_clone.repository_id), false)
            .await
        {
            Ok(issues) => {
                if let Some(issue) = issues
                    .into_iter()
                    .find(|issue| issue.id == key_clone.object_id)
                {
                    let _ = tx.send(UiEvent::IssueDetailLoaded {
                        request_id,
                        key: key_clone,
                        issue: Box::new(issue),
                    });
                } else {
                    let _ = tx.send(UiEvent::IssueDetailFailed {
                        request_id,
                        key: key_clone,
                        message: "Issue is not present in the local cache".into(),
                    });
                }
            }
            Err(error) => {
                let _ = tx.send(UiEvent::IssueDetailFailed {
                    request_id,
                    key: key_clone,
                    message: error.user_message(),
                });
            }
        }
    });
}

pub fn show_issue_detail(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    _service: &Arc<AppService>,
    _runtime: &tokio::runtime::Handle,
    _tx: &UnboundedSender<UiEvent>,
) {
    if components::text_button(ui, tokens, "← Back").clicked() {
        navigation::back(state);
        return;
    }
    ui.add_space(4.0 * tokens.scale);
    let key = state.selected_key.clone();
    let snapshot = state
        .queue
        .ready()
        .or(state.queue_last_good.as_ref())
        .cloned();
    let queue_row = key.as_ref().and_then(|key| {
        snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.rows.iter().find(|row| &row.key == key).cloned())
    });
    let loaded_issue = match &state.issue_detail {
        Load::Ready(issue) if key.as_ref().is_some_and(|key| key.object_id == issue.id) => {
            Some(issue.clone())
        }
        _ => None,
    };
    let Some(row) = queue_row else {
        if let Some(issue) = loaded_issue {
            return render_issue_detail(
                ui,
                state,
                tokens,
                &gitpilot_core::QueueRow {
                    key: key.clone().unwrap_or_else(|| {
                        gitpilot_core::WorkKey::issue(&issue.repository_id, &issue.id)
                    }),
                    group: gitpilot_core::Group::Unassigned,
                    reasons: gitpilot_core::attention::classify_issue(&issue),
                    title: issue.title.clone(),
                    number: issue.number,
                    author: issue.author.clone(),
                    updated_at: issue.updated_at,
                    origin: issue.origin.clone(),
                    repository_name: issue.repository_name.clone(),
                    draft: false,
                    requested_reviewers: vec![],
                    assignees: issue.assignees.clone(),
                    milestone: issue.milestone.clone(),
                    body: issue.body.clone(),
                    observation: gitpilot_core::Observation::verified(),
                    html_url: issue.html_url.clone(),
                },
            );
        }
        match &state.issue_detail {
            Load::Failed(message) => {
                components::error_banner(ui, tokens, message, &mut false);
            }
            Load::Loading(_) | Load::Idle => {
                components::loading(ui, tokens, "Loading issue from local cache");
            }
            Load::Ready(_) => {
                components::empty_state(
                    ui,
                    tokens,
                    "Issue unavailable",
                    "The issue is no longer present in the local cache.",
                    None,
                );
            }
        }
        return;
    };
    render_issue_detail(ui, state, tokens, &row);
}

fn render_issue_detail(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    row: &gitpilot_core::QueueRow,
) {
    ui.label(
        RichText::new(&row.title)
            .size(tokens.page())
            .strong()
            .color(tokens.text),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{} #{}", row.repository_name, row.number))
                .size(tokens.meta())
                .color(tokens.text_muted),
        );
        components::origin_badge(ui, tokens, row.origin.clone());
        ui.label(
            RichText::new(format!(
                "{} · updated {}",
                row.author,
                components::short_time(row.updated_at)
            ))
            .size(tokens.meta())
            .color(tokens.text_muted),
        );
        if row.assignees.is_empty() {
            components::badge(ui, tokens, "Unassigned", tokens.info);
        }
    });
    ui.add_space(10.0 * tokens.scale);
    components::divider(ui, tokens);
    if !row.body.trim().is_empty() {
        components::wrapped_text(
            ui,
            tokens,
            &row.body,
            tokens.font_body(),
            tokens.text_muted,
            ui.available_width().min(780.0 * tokens.scale),
        );
        ui.add_space(10.0 * tokens.scale);
    }
    components::panel(tokens).show(ui, |ui| {
        meta_pair(ui, tokens, "Author", &row.author);
        meta_pair(
            ui,
            tokens,
            "Assignee",
            &if row.assignees.is_empty() {
                "Unassigned".into()
            } else {
                row.assignees.join(", ")
            },
        );
        meta_pair(
            ui,
            tokens,
            "Milestone",
            row.milestone.as_deref().unwrap_or("None"),
        );
    });
    ui.add_space(8.0 * tokens.scale);
    ui.horizontal(|ui| {
        if components::button(ui, tokens, "Open on GitHub").clicked() && !row.html_url.is_empty() {
            let _ = webbrowser::open(&row.html_url);
        }
        if components::button(ui, tokens, "Inspect in Issues").clicked() {
            navigation::back(state);
            state.screen = crate::nav::Screen::Issues;
            state.selected_key = Some(row.key.clone());
        }
    });
}
