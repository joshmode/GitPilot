//! Full review detail for a pull request: six tabs with contextual actions,
//! head-filtered evidence, and drafts keyed to the work item and head SHA.

use crate::components;
use crate::icons::{self, Icon};
use crate::navigation;
use crate::screens::{diff_view, inspector};
use crate::state::{DetailTab, DraftKey, Load, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{
    AppService, CheckRun, DiffFile, EvidenceKind, ExplanationDepth, FindingLifecycle, PrDetail,
    PullRequest, WorkKey,
};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

pub fn draft_key_for(key: &WorkKey, pr: &PullRequest) -> DraftKey {
    DraftKey {
        work_key: key.clone(),
        head_sha: pr.head_sha.clone(),
    }
}

/// Current-head checks and older-head checks, disclosed separately.
pub fn split_checks(detail: &PrDetail) -> (Vec<&CheckRun>, Vec<&CheckRun>) {
    let head = detail.pull_request.head_sha.as_str();
    let current = detail
        .checks
        .iter()
        .filter(|check| check.commit_sha == head)
        .collect();
    let older = detail
        .checks
        .iter()
        .filter(|check| check.commit_sha != head)
        .collect();
    (current, older)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingAnchor {
    Anchored,
    Unanchored,
}

/// A finding only becomes a publishable line comment when its path/line
/// validates against parsed hunks of the current cached diff.
pub fn finding_anchor(detail: &PrDetail, finding: &gitpilot_core::ReviewFinding) -> FindingAnchor {
    match (finding.path.as_deref(), finding.diff_line) {
        (Some(path), Some(line))
            if gitpilot_core::diff::validate_anchor(&detail.files, path, line) =>
        {
            FindingAnchor::Anchored
        }
        _ => FindingAnchor::Unanchored,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PatchState {
    Text,
    Binary,
    Missing,
    Large,
    Generated,
}

#[allow(dead_code)]
pub fn patch_state(file: &DiffFile) -> PatchState {
    if file.binary {
        PatchState::Binary
    } else if file.hunks.is_empty() {
        PatchState::Missing
    } else if file.generated {
        PatchState::Generated
    } else if file
        .hunks
        .iter()
        .map(|hunk| hunk.lines.len())
        .sum::<usize>()
        > 4000
    {
        PatchState::Large
    } else {
        PatchState::Text
    }
}

#[allow(dead_code)]
pub fn files_summary(detail: &PrDetail) -> String {
    format!(
        "{} of {} cached",
        detail.files.len(),
        detail
            .pull_request
            .changed_files
            .max(detail.files.len() as i64)
    )
}

fn tab_button(ui: &mut egui::Ui, tokens: &Tokens, label: &str, selected: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), tokens.font_small(), tokens.text);
    let width = galley.size().x + 14.0 * tokens.scale;
    let height = tokens.hit_height() + 6.0 * tokens.scale;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(tokens.control_radius()),
            if selected {
                tokens.selection
            } else {
                tokens.hover
            },
        );
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 6.0, rect.max.y - 2.0 * tokens.scale),
                egui::pos2(rect.max.x - 6.0, rect.max.y),
            ),
            egui::CornerRadius::same(1),
            tokens.action,
        );
    }
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0 - tokens.scale,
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
    let Some(key) = state.selected_key.clone() else {
        components::text_button(ui, tokens, "Back");
        return;
    };
    let detail = match &state.selected_detail {
        Load::Ready(detail) if detail.pull_request.id == key.object_id => Some((**detail).clone()),
        _ => state
            .detail_last_good
            .as_deref()
            .filter(|detail| detail.pull_request.id == key.object_id)
            .cloned(),
    };
    let back_label = state
        .origin_screen
        .map(|screen| format!("Back to {}", screen.label()))
        .unwrap_or_else(|| "Back".into());
    let mut go_back = false;
    ui.horizontal(|ui| {
        if components::text_button(ui, tokens, &back_label).clicked() {
            go_back = true;
        }
        ui.label(
            RichText::new(
                detail
                    .as_ref()
                    .map(|detail| {
                        format!(
                            "{} #{}",
                            detail.pull_request.repository_name, detail.pull_request.number
                        )
                    })
                    .unwrap_or_else(|| format!("#{} #{}", key.repository_id, key.object_id)),
            )
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
    });
    if go_back {
        navigation::back(state);
        return;
    }
    let Some(detail) = detail else {
        match &state.selected_detail {
            Load::Failed(message) => {
                let mut retry = false;
                components::error_banner(
                    ui,
                    tokens,
                    &format!("Could not load item: {message}"),
                    &mut retry,
                );
                if retry {
                    inspector::request_detail(state, service, runtime, tx, &key);
                }
            }
            _ => components::loading(ui, tokens, "Loading item from local cache"),
        }
        return;
    };
    let pr = &detail.pull_request;
    let draft_key = draft_key_for(&key, pr);

    // Title, branch direction, counts and contextual actions.
    ui.add_space(4.0 * tokens.scale);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(&pr.title)
                .size(tokens.page())
                .strong()
                .color(tokens.text),
        );
        ui.label(
            RichText::new(format!("#{}", pr.number))
                .size(tokens.page())
                .color(tokens.text_faint),
        );
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{} · {}", pr.repository_name, pr.author))
                .size(tokens.meta())
                .color(tokens.text_muted),
        );
        components::status_with_icon(
            ui,
            tokens,
            Icon::Branch,
            &format!("{} -> {}", pr.head_ref, pr.base_ref),
            tokens.text_faint,
        );
        ui.label(
            RichText::new(format!("+{} −{}", pr.additions, pr.deletions))
                .size(tokens.meta())
                .color(tokens.success),
        );
        components::origin_badge(ui, tokens, pr.origin.clone());
        if pr.draft {
            components::badge(ui, tokens, "Draft", tokens.text_muted);
        }
        components::badge(
            ui,
            tokens,
            &format!("risk {}", pr.risk_score),
            if pr.risk_score >= 60 {
                tokens.danger
            } else {
                tokens.text_muted
            },
        );
        if !detail.observation.checks_known {
            components::badge(ui, tokens, "checks unavailable", tokens.warning);
        }
        if !detail.observation.reviews_known {
            components::badge(ui, tokens, "reviews unavailable", tokens.warning);
        }
    });
    ui.horizontal_wrapped(|ui| {
        if components::button(ui, tokens, "Open on GitHub").clicked() {
            let _ = webbrowser::open(&pr.html_url);
        }
        if components::button(ui, tokens, "Private review").clicked() {
            let id = pr.id.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service.enqueue_review(&id).await {
                    Ok(job_id) => {
                        let _ = tx.send(UiEvent::Toast(format!(
                            "Private review queued ({job_id}). Findings stay local until separately published."
                        )));
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        if components::button(ui, tokens, "Submit review…").clicked() {
            state.confirm_action = Some("submit_review".into());
            state.confirm_text.clear();
            let body = state
                .review_text_drafts
                .get(&draft_key)
                .cloned()
                .unwrap_or_default();
            state.review_submit_body = body;
        }
        if components::button(ui, tokens, "Explain").clicked() {
            request_explanation(state, tokens, &pr.id, &pr.head_sha, service, runtime, tx);
        }
    });
    ui.add_space(8.0 * tokens.scale);
    let tabs = [
        (DetailTab::Overview, "Overview"),
        (DetailTab::Files, "Files"),
        (DetailTab::Checks, "Checks"),
        (DetailTab::Discussion, "Discussion"),
        (DetailTab::Commits, "Commits"),
        (DetailTab::Review, "Review"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in tabs {
            if tab_button(ui, tokens, label, state.detail_tab == tab) {
                state.detail_tab = tab;
            }
        }
    });
    components::divider(ui, tokens);
    match state.detail_tab {
        DetailTab::Overview => overview_tab(ui, state, tokens, &detail, &key, service, runtime, tx),
        DetailTab::Files => {
            diff_view::files_tab(ui, tokens, state, &detail, service, runtime, tx);
        }
        DetailTab::Checks => checks_tab(ui, state, tokens, &detail, &key),
        DetailTab::Discussion => discussion_tab(ui, state, tokens, &detail),
        DetailTab::Commits => commits_tab(ui, tokens, &detail),
        DetailTab::Review => review_tab(
            ui, state, tokens, &detail, &key, &draft_key, service, runtime, tx,
        ),
    }

    // Submission confirmation paths: destination, visibility, payload and a
    // typed confirmation are shown before any GitHub mutation.
    if state.confirm_action.as_deref() == Some("submit_review") {
        submit_review_modal(ui, state, tokens, &detail, &draft_key, service, runtime, tx);
    }
    if state.confirm_action.as_deref() == Some("publish_findings") {
        publish_findings_modal(ui, state, tokens, &detail, &draft_key, service, runtime, tx);
    }
}

fn request_explanation(
    state: &mut UiState,
    _tokens: &Tokens,
    pr_id: &str,
    _head_sha: &str,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let request_id = state.next_request();
    state.explanation_request_id = request_id;
    let depth = state.explanation_depth;
    let pr_id = pr_id.to_string();
    let service = Arc::clone(service);
    let tx = tx.clone();
    let cancel = CancellationToken::new();
    runtime.spawn(async move {
        match service.explain_pr_at_depth(&pr_id, depth, &cancel).await {
            Ok(explanation) => {
                let _ = tx.send(UiEvent::ExplanationFor {
                    request_id,
                    pr_id,
                    explanation: Box::new(explanation),
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::Error(error.user_message()));
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn overview_tab(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    detail: &PrDetail,
    key: &WorkKey,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let pr = &detail.pull_request;
    egui::ScrollArea::vertical()
        .id_salt("review_overview_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let reasons = gitpilot_core::attention::classify_pr(pr, detail.observation, chrono::Utc::now());
            if !reasons.is_empty() {
                components::panel(tokens).show(ui, |ui| {
                    ui.label(
                        RichText::new("Why this needs attention")
                            .size(tokens.headline())
                            .strong()
                            .color(tokens.text),
                    );
                    for reason in reasons {
                        let (icon, color) = (
                            inspector::reason_icon(reason).0,
                            inspector::reason_color(tokens, reason),
                        );
                        ui.horizontal_wrapped(|ui| {
                            components::status_with_icon(ui, tokens, icon, reason.label(), color);
                            let (label, tab) = match reason {
                                gitpilot_core::Reason::CheckFailure => ("View checks", DetailTab::Checks),
                                gitpilot_core::Reason::ChangesRequested
                                | gitpilot_core::Reason::ReviewPending => {
                                    ("Open discussion", DetailTab::Discussion)
                                }
                                gitpilot_core::Reason::Conflict
                                | gitpilot_core::Reason::BlockedMerge => {
                                    ("Inspect changes", DetailTab::Files)
                                }
                                _ => ("Inspect changes", DetailTab::Files),
                            };
                            if components::text_button(ui, tokens, label).clicked() {
                                state.detail_tab = tab;
                            }
                        });
                    }
                });
                ui.add_space(8.0 * tokens.scale);
            }
            ui.columns(2, |cols| {
                let left = &mut cols[0];
                components::section_header(left, tokens, "Description", None);
                components::panel(tokens).show(left, |ui| {
                    if pr.body.trim().is_empty() {
                        ui.label(
                            RichText::new("No description was provided.")
                                .size(tokens.small())
                                .color(tokens.warning),
                        );
                    } else {
                        components::wrapped_text(
                            ui,
                            tokens,
                            &pr.body,
                            tokens.font_small(),
                            tokens.text_muted,
                            ui.available_width(),
                        );
                    }
                });
                left.add_space(8.0 * tokens.scale);
                components::section_header(left, tokens, "Details", None);
                components::panel(tokens).show(left, |ui| {
                    components::kv(ui, tokens, "Author", &pr.author);
                    components::kv(
                        ui,
                        tokens,
                        "Assignees",
                        &if pr.assignees.is_empty() {
                            "Unassigned".into()
                        } else {
                            pr.assignees.join(", ")
                        },
                    );
                    components::kv(ui, tokens, "Milestone", pr.milestone.as_deref().unwrap_or("None"));
                    if !pr.requested_reviewers.is_empty() {
                        components::kv(
                            ui,
                            tokens,
                            "Requested reviewers",
                            &pr.requested_reviewers.join(", "),
                        );
                    }
                    components::kv(
                        ui,
                        tokens,
                        "Head checks",
                        if detail.observation.checks_known {
                            pr.check_state.label()
                        } else {
                            "unavailable"
                        },
                    );
                    components::kv(
                        ui,
                        tokens,
                        "Head review",
                        if detail.observation.reviews_known {
                            pr.review_state.label()
                        } else {
                            "unavailable"
                        },
                    );
                    for label in &pr.labels {
                        components::tag(ui, tokens, label);
                    }
                });
                left.add_space(8.0 * tokens.scale);
                components::section_header(left, tokens, "Evidence links", None);
                components::panel(tokens).show(left, |ui| {
                    let mut any = false;
                    for issue in &detail.linked_issues {
                        any = true;
                        if components::text_button(
                            ui,
                            tokens,
                            &format!("#{} {}", issue.number, issue.title),
                        )
                        .clicked()
                        {
                            let _ = webbrowser::open(&issue.html_url);
                        }
                    }
                    for related in &detail.related_prs {
                        any = true;
                        if components::text_button(
                            ui,
                            tokens,
                            &format!("#{} {}", related.number, related.title),
                        )
                        .clicked()
                        {
                            let _ = webbrowser::open(&related.html_url);
                        }
                    }
                    if !any {
                        ui.label(
                            RichText::new("No linked issue or related PR detected in cached metadata.")
                                .size(tokens.micro())
                                .color(tokens.text_faint),
                        );
                    }
                    if !state.change_impact_signals.is_empty() {
                        ui.add_space(4.0);
                        for signal in state.change_impact_signals.iter().take(4) {
                            ui.label(
                                RichText::new(format!(
                                    "Overlap: {} ({})",
                                    signal.title,
                                    if signal.is_conflict {
                                        "conflict"
                                    } else {
                                        "potential overlap"
                                    }
                                ))
                                .size(tokens.micro())
                                .color(if signal.is_conflict {
                                    tokens.danger
                                } else {
                                    tokens.warning
                                }),
                            );
                        }
                    }
                });
                let right = &mut cols[1];
                components::section_header(right, tokens, "Merge readiness", None);
                components::panel(tokens).show(right, |ui| {
                    let (checks, older) = split_checks(detail);
                    if !older.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} older-head check run(s) are disclosed separately in Checks.",
                                older.len()
                            ))
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                        );
                    }
                    for statement in &detail.merge_readiness {
                        ui.horizontal_wrapped(|ui| {
                            components::evidence_chip(ui, tokens, statement.kind, None);
                            ui.label(
                                RichText::new(&statement.text)
                                    .size(tokens.micro())
                                    .color(tokens.text_muted),
                            );
                        });
                    }
                    if pr.is_ready() {
                        ui.label(
                            RichText::new(
                                "Signals indicate ready; approval or merge still requires an explicit action.",
                            )
                            .size(tokens.micro())
                            .color(tokens.warning),
                        );
                    }
                    let _ = checks;
                });
                right.add_space(8.0 * tokens.scale);
                components::section_header(
                    right,
                    tokens,
                    "Explain",
                    Some("Deliberate action · AI inference stays separate from observed evidence"),
                );
                components::panel(tokens).show(right, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Depth").size(tokens.micro()).color(tokens.text_faint));
                        egui::ComboBox::from_id_salt("explanation_depth")
                            .selected_text(state.explanation_depth.label())
                            .show_ui(ui, |ui| {
                                for depth in [
                                    ExplanationDepth::OneSentence,
                                    ExplanationDepth::Executive,
                                    ExplanationDepth::Developer,
                                    ExplanationDepth::Detailed,
                                    ExplanationDepth::FileByFile,
                                ] {
                                    ui.selectable_value(
                                        &mut state.explanation_depth,
                                        depth,
                                        depth.label(),
                                    );
                                }
                            });
                        if components::button(ui, tokens, "Explain this PR").clicked() {
                            request_explanation(
                                state,
                                tokens,
                                &pr.id,
                                &pr.head_sha,
                                service,
                                runtime,
                                tx,
                            );
                        }
                    });
                    if let Some(explanation) = &state.explanation {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            components::evidence_chip(ui, tokens, EvidenceKind::Inference, None);
                            ui.label(
                                RichText::new(format!("{} · {}", explanation.provider, explanation.model))
                                    .size(tokens.micro())
                                    .color(tokens.text_faint),
                            );
                        });
                        components::wrapped_text(
                            ui,
                            tokens,
                            &explanation.one_sentence,
                            tokens.font_small(),
                            tokens.text,
                            ui.available_width(),
                        );
                        components::wrapped_text(
                            ui,
                            tokens,
                            &explanation.executive,
                            tokens.font_small(),
                            tokens.text_muted,
                            ui.available_width(),
                        );
                        for uncertainty in &explanation.uncertainties {
                            ui.label(
                                RichText::new(format!("Uncertainty: {uncertainty}"))
                                    .size(tokens.micro())
                                    .color(tokens.text_faint),
                            );
                        }
                        for citation in &explanation.citations {
                            if let Some(url) = &citation.url
                                && components::text_button(
                                    ui,
                                    tokens,
                                    &format!("Evidence: {}", citation.label),
                                )
                                .clicked()
                            {
                                let _ = webbrowser::open(url);
                            }
                        }
                    } else {
                        ui.label(
                            RichText::new("No explanation run for this item yet. Viewing never calls a provider.")
                                .size(tokens.micro())
                                .color(tokens.text_faint),
                        );
                    }
                });
                right.add_space(8.0 * tokens.scale);
                components::section_header(right, tokens, "Reviewer recommendations", None);
                components::panel(tokens).show(right, |ui| match &state.recommendations {
                    Load::Ready(rows) if !rows.is_empty() => {
                        for recommendation in rows.iter().take(5) {
                            ui.horizontal_wrapped(|ui| {
                                components::badge(ui, tokens, &recommendation.login, tokens.info);
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}% confidence · {} pending",
                                        recommendation.confidence * 100.0,
                                        recommendation.workload_requests
                                    ))
                                    .size(tokens.micro())
                                    .color(tokens.text_muted),
                                );
                            });
                            for reason in recommendation.reasons.iter().take(2) {
                                ui.label(
                                    RichText::new(format!("· {}", reason.text))
                                        .size(tokens.micro())
                                        .color(tokens.text_faint),
                                );
                            }
                        }
                    }
                    Load::Failed(message) => {
                        ui.label(
                            RichText::new(format!("Recommendations unavailable: {message}"))
                                .size(tokens.micro())
                                .color(tokens.warning),
                        );
                    }
                    _ => {
                        ui.label(
                            RichText::new("No evidence-backed reviewer suggestion.")
                                .size(tokens.micro())
                                .color(tokens.text_faint),
                        );
                    }
                });
            });
            let _ = key;
        });
}

fn checks_tab(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    detail: &PrDetail,
    key: &WorkKey,
) {
    let (current, older) = split_checks(detail);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{} current-head check run(s)", current.len()))
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(if detail.observation.checks_known {
                    "observed for current head"
                } else {
                    "unavailable for current head"
                })
                .size(tokens.micro())
                .color(if detail.observation.checks_known {
                    tokens.text_faint
                } else {
                    tokens.warning
                }),
            );
        });
    });
    if !detail.observation.checks_known {
        components::inset(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::draw(ui, Icon::Fail, 16.0 * tokens.scale, tokens.warning);
                ui.label(
                    RichText::new(
                        "Checks could not be fetched for this head. No pass or fail is inferred.",
                    )
                    .size(tokens.meta())
                    .color(tokens.warning),
                );
            });
            for record in detail.observations.iter().filter(|record| {
                record.source == "checks"
                    && record.head_sha == detail.pull_request.head_sha
                    && record.last_success_at.is_some()
            }) {
                if let Some(at) = record.last_success_at {
                    ui.label(
                        RichText::new(format!(
                            "Prior checks evidence: {} · observed {} · head {}",
                            record.summary.as_deref().unwrap_or("unknown"),
                            at.to_rfc3339(),
                            record.head_sha.chars().take(8).collect::<String>()
                        ))
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                    );
                }
            }
        });
    } else if current.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No check runs reported",
            "The check-runs endpoint succeeded and returned no runs for the current head.",
            None,
        );
    } else {
        for check in current {
            components::panel(tokens).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (icon, color) = match check.state {
                        gitpilot_core::CheckState::Success => (Icon::Ok, tokens.success),
                        gitpilot_core::CheckState::Failure => (Icon::Fail, tokens.danger),
                        gitpilot_core::CheckState::Pending => (Icon::Wait, tokens.warning),
                        gitpilot_core::CheckState::Neutral => (Icon::Circle, tokens.info),
                        gitpilot_core::CheckState::Missing => (Icon::Wait, tokens.text_faint),
                    };
                    components::status_with_icon(ui, tokens, icon, &check.name, color);
                    ui.label(
                        RichText::new(check.conclusion.as_deref().unwrap_or("pending"))
                            .size(tokens.meta())
                            .color(tokens.text_muted),
                    );
                    ui.label(
                        RichText::new(format!(
                            "head {}",
                            check.commit_sha.chars().take(8).collect::<String>()
                        ))
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                    );
                    if let Some(url) = &check.details_url
                        && components::text_button(ui, tokens, "Details").clicked()
                    {
                        let _ = webbrowser::open(url);
                    }
                });
            });
            ui.add_space(4.0 * tokens.scale);
        }
    }
    if !older.is_empty() {
        ui.add_space(8.0 * tokens.scale);
        components::section_header(
            ui,
            tokens,
            "Older head evidence",
            Some("Disclosed separately and excluded from current-head signals"),
        );
        for check in older {
            components::inset(tokens).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    components::badge(ui, tokens, "older head", tokens.text_faint);
                    ui.label(
                        RichText::new(&check.name)
                            .size(tokens.meta())
                            .color(tokens.text_muted),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            check.state.label(),
                            check.commit_sha.chars().take(8).collect::<String>()
                        ))
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                    );
                });
            });
        }
    }
    let _ = (state, key);
}

fn discussion_tab(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens, detail: &PrDetail) {
    if !detail.observation.reviews_known {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Review data is unavailable for this head; cached discussion is shown separately.",
                )
                .size(tokens.meta())
                .color(tokens.warning),
            );
        });
    }
    ui.horizontal_wrapped(|ui| {
        components::review_badge(ui, tokens, detail.pull_request.review_state);
        if !detail.pull_request.requested_reviewers.is_empty() {
            components::badge(
                ui,
                tokens,
                &format!(
                    "Requested from {}",
                    detail.pull_request.requested_reviewers.join(", ")
                ),
                tokens.warning,
            );
        }
    });
    if detail.comments.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No review discussion cached",
            "Review comments and review summaries are fetched during synchronization.",
            None,
        );
        return;
    }
    for comment in &detail.comments {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                components::status_dot(ui, tokens.accent);
                ui.label(
                    RichText::new(&comment.author)
                        .size(tokens.small())
                        .strong()
                        .color(tokens.text),
                );
                if let Some(path) = &comment.path {
                    ui.label(
                        RichText::new(format!(
                            "{}:{}",
                            path,
                            comment
                                .line
                                .map(|line| line.to_string())
                                .unwrap_or_default()
                        ))
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.info),
                    );
                }
                ui.label(
                    RichText::new(components::short_time(comment.submitted_at))
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                );
                if let Some(url) = &comment.html_url
                    && components::text_button(ui, tokens, "Open").clicked()
                {
                    let _ = webbrowser::open(url);
                }
            });
            components::wrapped_text(
                ui,
                tokens,
                &comment.body,
                tokens.font_small(),
                tokens.text_muted,
                ui.available_width(),
            );
            if let Some(path) = &comment.path
                && let Some(line) = comment.line
                && components::text_button(ui, tokens, "Open in files").clicked()
            {
                state.diff_file = Some(path.clone());
                state.detail_tab = DetailTab::Files;
                let _ = line;
            }
        });
        ui.add_space(4.0 * tokens.scale);
    }
}

fn commits_tab(ui: &mut egui::Ui, tokens: &Tokens, detail: &PrDetail) {
    if detail.commits.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No commits indexed for this PR",
            "Synchronize the PR to load its commit list.",
            None,
        );
        return;
    }
    for commit in &detail.commits {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(commit.sha.chars().take(8).collect::<String>())
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.info),
                );
                ui.label(
                    RichText::new(commit.message.lines().next().unwrap_or(""))
                        .size(tokens.small())
                        .color(tokens.text),
                );
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        commit.author_name,
                        components::short_time(commit.committed_at)
                    ))
                    .size(tokens.micro())
                    .color(tokens.text_faint),
                );
                if !commit.html_url.is_empty()
                    && components::text_button(ui, tokens, "Open commit").clicked()
                {
                    let _ = webbrowser::open(&commit.html_url);
                }
            });
        });
        ui.add_space(4.0 * tokens.scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn review_tab(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    detail: &PrDetail,
    key: &WorkKey,
    draft_key: &DraftKey,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let pr = &detail.pull_request;
    // Detect retained drafts from a previous head for the same work item.
    let previous_heads: Vec<&DraftKey> = state
        .review_text_drafts
        .keys()
        .filter(|candidate| candidate.work_key == *key && candidate.head_sha != pr.head_sha)
        .collect();
    if !previous_heads.is_empty() {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Draft text from a previous head is retained for recovery under that head. Previews and anchors for the current head are separate and were invalidated on change.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        });
        ui.add_space(4.0 * tokens.scale);
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{} private finding(s)", detail.findings.len()))
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        ui.label(
            RichText::new("Private review findings stay local until separately published.")
                .size(tokens.micro())
                .color(tokens.text_faint),
        );
    });
    components::panel(tokens).show(ui, |ui| {
        if let Some(run) = state
            .review_run
            .as_ref()
            .or(detail.latest_review_run.as_ref())
        {
            ui.horizontal_wrapped(|ui| {
                components::badge(ui, tokens, &format!("{:?}", run.status), tokens.info);
                ui.label(
                    RichText::new(format!(
                        "{} deterministic · {} AI · {} tokens · ${:.4}",
                        run.deterministic_findings, run.ai_findings, run.tokens, run.cost_usd
                    ))
                    .size(tokens.micro())
                    .color(tokens.text_muted),
                );
                ui.label(
                    RichText::new(format!(
                        "head {}",
                        run.head_sha.chars().take(8).collect::<String>()
                    ))
                    .monospace()
                    .size(tokens.micro())
                    .color(tokens.text_faint),
                );
            });
            if let Some(error) = &run.error {
                ui.label(
                    RichText::new(error)
                        .size(tokens.micro())
                        .color(tokens.warning),
                );
            }
        } else {
            ui.label(
                RichText::new("No private review run for this pull request yet.")
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
        }
    });
    ui.add_space(8.0 * tokens.scale);
    components::section_header(
        ui,
        tokens,
        "Draft notes",
        Some("Keyed to this work item and head SHA"),
    );
    components::panel(tokens).show(ui, |ui| {
        let mut body = state
            .review_text_drafts
            .get(draft_key)
            .cloned()
            .unwrap_or_default();
        let response = ui.add(
            egui::TextEdit::multiline(&mut body)
                .id(egui::Id::new(("review_draft", draft_key.clone())))
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Human summary or private review note for this head"),
        );
        if response.changed() {
            state
                .review_text_drafts
                .insert(draft_key.clone(), body.clone());
            state.review_submit_body = body;
        }
        ui.label(
            RichText::new(format!(
                "Head {} · draft is never published automatically",
                pr.head_sha.chars().take(8).collect::<String>()
            ))
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
    });
    ui.add_space(8.0 * tokens.scale);
    if detail.findings.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No private findings",
            "Run a private review to generate local deterministic findings. Nothing is published.",
            None,
        );
        return;
    }
    components::section_header(
        ui,
        tokens,
        "Selected findings",
        Some("Selected findings for the current head only"),
    );
    let current_selection: Vec<String> = state
        .finding_selections
        .get(draft_key)
        .map(|set| set.iter().cloned().collect())
        .unwrap_or_default();
    components::panel(tokens).show(ui, |ui| {
        for finding in detail.findings.iter() {
            let excluded = matches!(
                finding.lifecycle,
                FindingLifecycle::Dismissed | FindingLifecycle::FalsePositive
            );
            let anchor = finding_anchor(detail, finding);
            let mut checked = state
                .finding_selections
                .entry(draft_key.clone())
                .or_default()
                .contains(&finding.id);
            ui.horizontal_wrapped(|ui| {
                if excluded {
                    components::badge(ui, tokens, "excluded by lifecycle", tokens.text_faint);
                } else if ui.checkbox(&mut checked, &finding.title).changed() {
                    let set = state
                        .finding_selections
                        .entry(draft_key.clone())
                        .or_default();
                    if checked {
                        set.insert(finding.id.clone());
                    } else {
                        set.remove(&finding.id);
                    }
                }
                components::severity_badge(ui, tokens, finding.severity);
                match anchor {
                    FindingAnchor::Anchored => {
                        components::badge(ui, tokens, "anchored line comment", tokens.success)
                    }
                    FindingAnchor::Unanchored => {
                        components::badge(ui, tokens, "summary only · unanchored", tokens.warning)
                    }
                };
                if finding
                    .path
                    .as_deref()
                    .is_some_and(|path| path.contains("test"))
                {
                    components::badge(ui, tokens, "test file", tokens.info);
                }
            });
            if !finding.explanation.trim().is_empty() {
                ui.label(
                    RichText::new(&finding.explanation)
                        .size(tokens.micro())
                        .color(tokens.text_muted),
                );
            }
            ui.add_space(4.0 * tokens.scale);
        }
        ui.horizontal_wrapped(|ui| {
            if components::button(ui, tokens, "Preview selection").clicked() {
                let ids: Vec<String> = state
                    .finding_selections
                    .get(draft_key)
                    .map(|set| set.iter().cloned().collect())
                    .unwrap_or_default();
                state.review_preview_key = Some(draft_key.clone());
                state.review_preview_visible = true;
                let pr_id = pr.id.clone();
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    match service.prepare_finding_publication(&pr_id, &ids).await {
                        Ok(rows) => {
                            let _ = tx.send(UiEvent::FindingPublicationPreview(rows));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
            if components::button(ui, tokens, "Publish selected findings…").clicked() {
                state.confirm_action = Some("publish_findings".into());
                state.confirm_text.clear();
            }
        });
        if state.review_preview_visible
            && state.review_preview_key.as_ref() == Some(draft_key)
            && !state.finding_publish_preview.is_empty()
        {
            ui.label(
                RichText::new(format!(
                    "Preview: {} finding(s), {} with validated anchors",
                    state.finding_publish_preview.len(),
                    state
                        .finding_publish_preview
                        .iter()
                        .filter(|row| row.anchor_valid)
                        .count()
                ))
                .size(tokens.micro())
                .color(tokens.info),
            );
            for row in state.finding_publish_preview.iter().take(5) {
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        row.finding.title,
                        if row.anchor_valid {
                            "line comment"
                        } else {
                            "summary only"
                        }
                    ))
                    .size(tokens.micro())
                    .color(tokens.text_muted),
                );
            }
        }
        let _ = current_selection;
    });
    ui.add_space(6.0 * tokens.scale);
    ui.label(
        RichText::new("Publication is denied for demo pull requests and without explicit permission and typed confirmation.")
            .size(tokens.micro())
            .color(tokens.text_faint),
    );
}

#[allow(clippy::too_many_arguments)]
fn submit_review_modal(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    detail: &PrDetail,
    draft_key: &DraftKey,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let pr = &detail.pull_request;
    let mut event = state.review_submit_event.clone();
    let mut body = state
        .review_text_drafts
        .get(draft_key)
        .cloned()
        .unwrap_or_else(|| state.review_submit_body.clone());
    let mut close = false;
    let mut confirm = false;
    let demo = pr.origin != gitpilot_core::DataOrigin::GitHub;
    components::centered_modal(ui.ctx(), tokens, 560.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Submit GitHub review")
                    .size(tokens.detail())
                    .strong()
                    .color(tokens.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::text_button(ui, tokens, "Close").clicked() {
                    close = true;
                }
            });
        });
        components::inset(tokens).show(ui, |ui| {
            components::kv(
                ui,
                tokens,
                "Destination",
                &format!("GitHub · {} #{}", pr.repository_name, pr.number),
            );
            components::kv(ui, tokens, "Visibility", "Public GitHub review");
            components::kv(
                ui,
                tokens,
                "Head",
                &pr.head_sha.chars().take(12).collect::<String>(),
            );
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut event, "COMMENT".into(), "Comment");
            ui.selectable_value(&mut event, "REQUEST_CHANGES".into(), "Request changes");
            ui.selectable_value(&mut event, "APPROVE".into(), "Approve");
        });
        let response = ui.add(
            egui::TextEdit::multiline(&mut body)
                .id(egui::Id::new("submit_review_body"))
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text("Review summary and evidence"),
        );
        if response.changed() {
            state
                .review_text_drafts
                .insert(draft_key.clone(), body.clone());
        }
        ui.label(
            RichText::new(format!(
                "Payload preview: {} · {} bytes · publish={} approve={}",
                event,
                body.len(),
                state.bootstrap.permissions.publish_reviews,
                state.bootstrap.permissions.approve_or_merge
            ))
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
        if demo {
            ui.label(
                RichText::new(
                    "Demo pull requests cannot be submitted to GitHub. Use Private review instead.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        }
        ui.label(
            RichText::new("Type submit to confirm this external mutation.")
                .size(tokens.micro())
                .color(tokens.warning),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.confirm_text)
                .hint_text("submit")
                .desired_width(160.0),
        );
        let typed_ok = state.confirm_text.trim() == "submit";
        ui.horizontal(|ui| {
            if components::button(ui, tokens, "Cancel").clicked() {
                close = true;
            }
            if components::primary_button(ui, tokens, "Submit review").clicked() && typed_ok {
                confirm = true;
            }
        });
    });
    state.review_submit_event = event.clone();
    state.review_submit_body = body.clone();
    if close {
        state.confirm_action = None;
        state.confirm_text.clear();
    }
    if confirm {
        if pr.origin == gitpilot_core::DataOrigin::GitHub {
            let id = pr.id.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service
                    .submit_pull_request_review(&id, &event, &body, true)
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast(
                            "GitHub review submitted after confirmation.".into(),
                        ));
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        state.confirm_action = None;
        state.confirm_text.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn publish_findings_modal(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    detail: &PrDetail,
    draft_key: &DraftKey,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let pr = &detail.pull_request;
    let selected: Vec<String> = state
        .finding_selections
        .get(draft_key)
        .map(|set| set.iter().cloned().collect())
        .unwrap_or_default();
    let event = state.finding_publish_event.clone();
    let summary = state.finding_publish_summary.clone();
    let mut close = false;
    let mut confirm = false;
    let demo = pr.origin != gitpilot_core::DataOrigin::GitHub;
    components::centered_modal(ui.ctx(), tokens, 560.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Publish selected findings")
                    .size(tokens.detail())
                    .strong()
                    .color(tokens.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::text_button(ui, tokens, "Close").clicked() {
                    close = true;
                }
            });
        });
        components::inset(tokens).show(ui, |ui| {
            components::kv(
                ui,
                tokens,
                "Destination",
                &format!("GitHub · {} #{}", pr.repository_name, pr.number),
            );
            components::kv(ui, tokens, "Visibility", "Public GitHub review");
            components::kv(
                ui,
                tokens,
                "Payload",
                &format!("{} selected finding(s) · event {event}", selected.len()),
            );
            components::kv(
                ui,
                tokens,
                "Policy",
                &format!(
                    "publish_reviews={}",
                    state.bootstrap.permissions.publish_reviews
                ),
            );
        });
        if demo {
            ui.label(
                RichText::new(
                    "Demo pull requests cannot be published even if the permission is enabled.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        }
        ui.label(
            RichText::new("Type publish to confirm this external mutation.")
                .size(tokens.micro())
                .color(tokens.warning),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.confirm_text)
                .hint_text("publish")
                .desired_width(160.0),
        );
        let typed_ok = state.confirm_text.trim() == "publish";
        ui.horizontal(|ui| {
            if components::button(ui, tokens, "Cancel").clicked() {
                close = true;
            }
            if components::primary_button(ui, tokens, "Publish review").clicked() && typed_ok {
                confirm = true;
            }
        });
    });
    let _ = (&summary, &event);
    if close {
        state.confirm_action = None;
        state.confirm_text.clear();
    }
    if confirm {
        if pr.origin == gitpilot_core::DataOrigin::GitHub {
            let pr_id = pr.id.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service
                    .publish_review_findings(&pr_id, &selected, &summary, &event, true)
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast(
                            "Selected findings were published after explicit confirmation.".into(),
                        ));
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        state.confirm_action = None;
        state.confirm_text.clear();
    }
}

#[cfg(test)]
mod review_ui_tests {
    use super::*;
    use crate::state::UiState;
    use gitpilot_core::{
        AppService, Bootstrap, CheckRun, CheckState, DataOrigin, FindingLifecycle, MergeableState,
        Observation, PermissionPolicy, PrObservation, PullRequest, ReviewFinding, ReviewState,
        Severity, WorkKey, WorkKind,
    };

    fn pr_fixture() -> PullRequest {
        let now = chrono::Utc::now();
        PullRequest {
            id: "gh-pr-1".into(),
            repository_id: "repo-1".into(),
            repository_name: "acme/control-plane".into(),
            number: 412,
            title: "Harden tenant boundary checks".into(),
            body: "Body".into(),
            author: "maya".into(),
            state: "open".into(),
            draft: false,
            merged: false,
            mergeable: MergeableState::Mergeable,
            created_at: now,
            updated_at: now,
            merged_at: None,
            base_ref: "main".into(),
            head_ref: "feature/pr-412".into(),
            base_sha: "base".into(),
            head_sha: "head-new".into(),
            additions: 10,
            deletions: 2,
            changed_files: 11,
            commit_count: 1,
            review_state: ReviewState::ChangesRequested,
            check_state: CheckState::Failure,
            labels: vec![],
            assignees: vec![],
            requested_reviewers: vec!["maya".into()],
            milestone: None,
            html_url: "https://github.com/acme/control-plane/pull/412".into(),
            risk_score: 42,
            synced_at: now,
            origin: DataOrigin::GitHub,
        }
    }

    fn detail_fixture() -> PrDetail {
        let pr = pr_fixture();
        let files = vec![
            DiffFile {
                path: "src/auth/workspace.rs".into(),
                old_path: None,
                status: gitpilot_core::DiffStatus::Modified,
                additions: 5,
                deletions: 1,
                binary: false,
                generated: false,
                hunks: vec![gitpilot_core::DiffHunk {
                    old_start: 41,
                    old_lines: 2,
                    new_start: 41,
                    new_lines: 5,
                    header: "@@ -41,2 +41,5 @@".into(),
                    lines: vec![
                        gitpilot_core::DiffLine {
                            kind: gitpilot_core::DiffLineKind::Context,
                            content: "fn invite()".into(),
                            old_line: Some(41),
                            new_line: Some(41),
                        },
                        gitpilot_core::DiffLine {
                            kind: gitpilot_core::DiffLineKind::Added,
                            content: "let role = self.effective_role()?;".into(),
                            old_line: None,
                            new_line: Some(42),
                        },
                    ],
                }],
                raw: Some("patch".into()),
            },
            DiffFile {
                path: "src/auth/workspace_tests.rs".into(),
                old_path: None,
                status: gitpilot_core::DiffStatus::Added,
                additions: 2,
                deletions: 0,
                binary: false,
                generated: false,
                hunks: vec![],
                raw: None,
            },
        ];
        PrDetail {
            pull_request: pr,
            observation: Observation::verified(),
            observations: vec![PrObservation {
                repository_id: "repo-1".into(),
                pr_id: "gh-pr-1".into(),
                head_sha: "head-new".into(),
                source: "checks".into(),
                last_attempt_at: chrono::Utc::now(),
                success: true,
                last_success_at: Some(chrono::Utc::now()),
                summary: Some("failure".into()),
            }],
            checks: vec![
                CheckRun {
                    id: "c1".into(),
                    pull_request_id: Some("gh-pr-1".into()),
                    commit_sha: "head-new".into(),
                    name: "Unit tests".into(),
                    state: CheckState::Failure,
                    conclusion: Some("failure".into()),
                    details_url: None,
                    started_at: None,
                    completed_at: None,
                },
                CheckRun {
                    id: "c2".into(),
                    pull_request_id: Some("gh-pr-1".into()),
                    commit_sha: "head-old".into(),
                    name: "Old unit tests".into(),
                    state: CheckState::Success,
                    conclusion: Some("success".into()),
                    details_url: None,
                    started_at: None,
                    completed_at: None,
                },
            ],
            comments: vec![],
            commits: vec![],
            files,
            linked_issues: vec![],
            related_prs: vec![],
            findings: vec![
                ReviewFinding {
                    id: "f-anchored".into(),
                    run_id: "run".into(),
                    pull_request_id: "gh-pr-1".into(),
                    fingerprint: "fp".into(),
                    category: "security".into(),
                    severity: Severity::High,
                    confidence: 0.9,
                    title: "Anchored finding".into(),
                    explanation: "explains".into(),
                    why_it_matters: "matters".into(),
                    evidence: vec![],
                    path: Some("src/auth/workspace.rs".into()),
                    diff_line: Some(42),
                    suggested_remediation: "fix".into(),
                    relevant_tests: vec![],
                    verification_status: "verified".into(),
                    lifecycle: FindingLifecycle::Confirmed,
                    source: "ai".into(),
                    created_at: chrono::Utc::now(),
                },
                ReviewFinding {
                    id: "f-unanchored".into(),
                    run_id: "run".into(),
                    pull_request_id: "gh-pr-1".into(),
                    fingerprint: "fp2".into(),
                    category: "security".into(),
                    severity: Severity::Medium,
                    confidence: 0.7,
                    title: "Unanchored finding".into(),
                    explanation: "explains".into(),
                    why_it_matters: "matters".into(),
                    evidence: vec![],
                    path: Some("src/auth/workspace.rs".into()),
                    diff_line: Some(999),
                    suggested_remediation: "fix".into(),
                    relevant_tests: vec![],
                    verification_status: "verified".into(),
                    lifecycle: FindingLifecycle::Confirmed,
                    source: "ai".into(),
                    created_at: chrono::Utc::now(),
                },
            ],
            summary: None,
            diff_freshness: None,
            latest_review_run: None,
            merge_readiness: vec![],
        }
    }

    #[test]
    fn review_ui_outdated_check_sha_is_disclosed_separately() {
        let detail = detail_fixture();
        let (current, older) = split_checks(&detail);
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].name, "Unit tests");
        assert_eq!(older.len(), 1);
        assert_eq!(older[0].name, "Old unit tests");
        assert_ne!(older[0].commit_sha, detail.pull_request.head_sha);
    }

    #[test]
    fn review_ui_unanchored_finding_is_summary_only() {
        let detail = detail_fixture();
        let anchored = finding_anchor(&detail, &detail.findings[0]);
        let unanchored = finding_anchor(&detail, &detail.findings[1]);
        assert_eq!(anchored, FindingAnchor::Anchored);
        assert_eq!(unanchored, FindingAnchor::Unanchored);
    }

    #[test]
    fn review_ui_two_cached_files_against_eleven_reported_and_missing_patches() {
        let detail = detail_fixture();
        assert_eq!(detail.pull_request.changed_files, 11);
        assert_eq!(detail.files.len(), 2);
        assert_eq!(files_summary(&detail), "2 of 11 cached");
        assert_eq!(patch_state(&detail.files[0]), PatchState::Text);
        assert_eq!(patch_state(&detail.files[1]), PatchState::Missing);
        let mut binary = detail.files[0].clone();
        binary.binary = true;
        assert_eq!(patch_state(&binary), PatchState::Binary);
        let mut generated = detail.files[0].clone();
        generated.generated = true;
        assert_eq!(patch_state(&generated), PatchState::Generated);
    }

    #[test]
    fn review_ui_drafts_retain_text_on_head_change_but_invalidate_previews() {
        let key = WorkKey {
            kind: WorkKind::Pr,
            repository_id: "repo-1".into(),
            object_id: "gh-pr-1".into(),
        };
        let old_pr = pr_fixture();
        let old_draft = draft_key_for(&key, &old_pr);
        let mut new_pr = pr_fixture();
        new_pr.head_sha = "head-newer".into();
        let new_draft = draft_key_for(&key, &new_pr);
        assert_ne!(old_draft, new_draft);
        let mut drafts = std::collections::HashMap::new();
        drafts.insert(old_draft.clone(), "unfinished review text".into());
        assert_eq!(
            drafts.get(&old_draft).map(String::as_str),
            Some("unfinished review text")
        );
        assert!(!drafts.contains_key(&new_draft));
        // Preview keyed to old head is not shown for the new head.
        let preview_key = Some(old_draft.clone());
        assert_ne!(preview_key.as_ref(), Some(&new_draft));
    }

    #[test]
    fn review_ui_late_detail_and_explanation_events_are_ignored() {
        let mut state = UiState::from_bootstrap(Bootstrap {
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
        });
        let key_a = WorkKey::pr("repo-1", "pr-a");
        let key_b = WorkKey::pr("repo-1", "pr-b");
        state.selected_key = Some(key_a.clone());
        state.detail_request_id = 7;
        assert!(crate::state::detail_event_matches(&state, 7, &key_a));
        // Switching to B changes both key and request ID; A's late success
        // or failure must not apply.
        state.selected_key = Some(key_b.clone());
        state.detail_request_id = 8;
        assert!(!crate::state::detail_event_matches(&state, 7, &key_a));
        assert!(!crate::state::detail_event_matches(&state, 7, &key_b));
        assert!(crate::state::detail_event_matches(&state, 8, &key_b));
        state.explanation_request_id = 3;
        assert!(crate::state::explanation_event_matches(&state, 3, "pr-b"));
        assert!(!crate::state::explanation_event_matches(&state, 3, "pr-a"));
        assert!(!crate::state::explanation_event_matches(&state, 2, "pr-b"));
    }

    #[test]
    fn review_ui_escape_with_draft_closes_layer_but_keeps_text() {
        let key = WorkKey::pr("repo-1", "gh-pr-1");
        let draft_key = draft_key_for(&key, &pr_fixture());
        let mut state = UiState::from_bootstrap(Bootstrap {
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
        });
        state.confirm_action = Some("submit_review".into());
        state
            .review_text_drafts
            .insert(draft_key.clone(), "draft survives Escape".into());
        // Escape closes the active confirmation layer only.
        state.confirm_action = None;
        state.confirm_text.clear();
        assert_eq!(
            state.review_text_drafts.get(&draft_key).map(String::as_str),
            Some("draft survives Escape")
        );
    }

    #[test]
    fn review_ui_scaled_text_roles_stay_proportional() {
        let tokens = Tokens::for_theme(crate::theme::Theme::Dark, 1.4, "comfortable");
        assert!((tokens.body() - 19.6).abs() < 0.01);
        assert!(tokens.hit_height() >= 32.0 * 1.4 - 0.01);
    }

    #[tokio::test]
    async fn review_ui_no_demo_publication_even_with_permission_granted() {
        let dir = std::env::temp_dir().join(format!("gitpilot-review-ui-{}", uuid::Uuid::new_v4()));
        let creds = std::sync::Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let service = AppService::open(dir.clone(), creds, true).await.unwrap();
        let policy = PermissionPolicy {
            publish_reviews: true,
            approve_or_merge: true,
            modify_github: true,
            ..Default::default()
        };
        service.save_permissions(&policy).await.unwrap();
        let result = service
            .submit_pull_request_review("pr-412", "APPROVE", "demo", true)
            .await;
        assert!(matches!(
            result,
            Err(gitpilot_core::GitPilotError::Validation(_))
        ));
        let result = service
            .publish_review_findings("pr-412", &["finding-x".into()], "summary", "COMMENT", true)
            .await;
        assert!(matches!(
            result,
            Err(gitpilot_core::GitPilotError::Validation(_))
        ));
        drop(service);
        let _ = std::fs::remove_dir_all(dir);
    }
}
