//! Issues list and live-target composer. Search and filters stay above one
//! scrollable list; creation is an explicit action with a fixed destination
//! and typed confirmation. Draft text is preserved on failure and scope
//! changes never silently retarget a live draft.

use crate::components;
use crate::icons::Icon;
use crate::navigation;
use crate::state::{Load, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, DataOrigin, Issue, Repository};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn issues_query_key(state: &UiState) -> String {
    format!(
        "{}|{}",
        state.repository_scope.as_deref().unwrap_or("all"),
        state.issue_open_only
    )
}

pub fn request_issues(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let scope = state.repository_scope.clone();
    let key = issues_query_key(state);
    let request_id = state.next_request();
    state.issues_request_id = request_id;
    state.issues_request_key = key.clone();
    state.issues_list = Load::Loading(request_id);
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service.issues(scope.as_deref()).await {
            Ok(rows) => {
                let _ = tx.send(UiEvent::IssuesLoaded {
                    request_id,
                    key,
                    rows,
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::IssuesFailed {
                    request_id,
                    key,
                    message: error.user_message(),
                });
            }
        }
    });
}

pub fn resolve_composer_target(state: &UiState) -> Option<String> {
    state
        .issue_composer_target
        .clone()
        .or_else(|| state.issue_repository.clone())
        .filter(|id| {
            state
                .bootstrap
                .repositories
                .iter()
                .any(|repo| &repo.id == id)
        })
}

pub fn composer_target_is_live(state: &UiState) -> bool {
    resolve_composer_target(state).is_some_and(|id| {
        state
            .bootstrap
            .repositories
            .iter()
            .any(|repo| repo.id == id && repo.origin == DataOrigin::GitHub)
    })
}

pub fn filtered_issues<'a>(state: &UiState, rows: &'a [Issue]) -> Vec<&'a Issue> {
    let needle = state.issues_search.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|issue| !state.issue_open_only || issue.state == "open")
        .filter(|issue| {
            needle.is_empty()
                || issue.title.to_ascii_lowercase().contains(&needle)
                || issue.repository_name.to_ascii_lowercase().contains(&needle)
                || issue.author.to_ascii_lowercase().contains(&needle)
                || format!("#{}", issue.number).contains(&needle)
                || issue
                    .assignees
                    .iter()
                    .any(|assignee| assignee.to_ascii_lowercase().contains(&needle))
        })
        .collect()
}

pub fn show(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    if !state.saved_issue_views_requested {
        state.saved_issue_views_requested = true;
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            if let Ok(views) = service.store.saved_views("issues").await {
                let _ = tx.send(UiEvent::IssueViews(views));
            }
        });
    }
    let query_key = issues_query_key(state);
    if state.issues_list.is_idle()
        || (state.issues_key != query_key && !state.issues_list.is_loading())
    {
        request_issues(state, service, runtime, tx);
    }
    let live_repos: Vec<Repository> = state
        .bootstrap
        .repositories
        .iter()
        .filter(|repo| repo.origin == DataOrigin::GitHub)
        .cloned()
        .collect();
    let mut open_composer = false;
    components::page_header(
        ui,
        tokens,
        "Issues",
        "Cached issues with assignments, labels and milestone context",
        |ui| {
            if components::button(ui, tokens, "Refresh").clicked() {
                request_issues(state, service, runtime, tx);
            }
            if !live_repos.is_empty()
                && components::primary_button(ui, tokens, "New issue").clicked()
            {
                open_composer = true;
            }
        },
    );
    if open_composer {
        state.issue_composer_open = true;
        state.issue_composer_confirm = false;
        state.issue_composer_error = None;
        // Establish the destination only when the composer is explicitly
        // opened. Later scope changes never mutate it.
        if state.issue_composer_target.is_none()
            || !live_repos
                .iter()
                .any(|repo| Some(&repo.id) == state.issue_composer_target.as_ref())
        {
            state.issue_composer_target = state
                .repository_scope
                .clone()
                .filter(|id| live_repos.iter().any(|repo| &repo.id == id))
                .or_else(|| live_repos.first().map(|repo| repo.id.clone()));
        }
    }
    ui.horizontal_wrapped(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.issues_search)
                .id(egui::Id::new("active_filter"))
                .hint_text("Search title, #number, author, assignee or repository")
                .desired_width(320.0 * tokens.scale),
        );
        if state.request_filter_focus {
            response.request_focus();
            state.request_filter_focus = false;
        }
        if ui.selectable_label(state.issue_open_only, "Open").clicked() {
            state.issue_open_only = true;
        }
        if ui
            .selectable_label(!state.issue_open_only, "All issues")
            .clicked()
        {
            state.issue_open_only = false;
        }
        if components::button(ui, tokens, "Save view").clicked() {
            let name = format!(
                "Issues · {}",
                if state.issues_search.trim().is_empty() {
                    "all"
                } else {
                    state.issues_search.trim()
                }
            );
            let query = state.issues_search.clone();
            let open_only = state.issue_open_only;
            let repository_id = state.repository_scope.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service
                    .save_issue_view(&name, &query, open_only, repository_id.as_deref())
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast(format!("Saved issue view “{name}”")));
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
    });
    if let Some(message) = state.issues_list.failed().map(str::to_string) {
        let mut retry = false;
        components::error_banner(ui, tokens, &message, &mut retry);
        if retry {
            request_issues(state, service, runtime, tx);
        }
    }
    if state.issues_list.is_loading() && state.issues_last_good.is_empty() {
        components::loading(ui, tokens, "Loading issues from the local cache");
    }
    let rows: Vec<Issue> = match &state.issues_list {
        Load::Ready(rows) => rows.clone(),
        Load::Failed(_) | Load::Loading(_) | Load::Idle => state.issues_last_good.clone(),
    };
    let visible = filtered_issues(state, &rows);
    ui.label(
        RichText::new(format!(
            "{} issue(s){}",
            visible.len(),
            if state.issue_open_only {
                " · open only"
            } else {
                ""
            }
        ))
        .size(tokens.meta())
        .color(tokens.text_faint),
    );
    if visible.is_empty() && !state.issues_list.is_loading() {
        let (title, message) = if rows.is_empty() {
            (
                "No issues cached",
                "Synchronize a repository or adjust the scope to populate this list.",
            )
        } else {
            (
                "No matching issues",
                "Adjust the search or switch between Open and All issues.",
            )
        };
        components::empty_state(ui, tokens, title, message, None);
    } else {
        egui::ScrollArea::vertical()
            .id_salt("issue_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for issue in visible {
                    let key = gitpilot_core::WorkKey::issue(&issue.repository_id, &issue.id);
                    let selected =
                        navigation::work_key_id(state.selected_key.as_ref().unwrap_or(&key))
                            == navigation::work_key_id(&key)
                            && state.selected_key.is_some();
                    let (status_icon, status_color) =
                        if issue.assignees.is_empty() && issue.state == "open" {
                            (Some(Icon::Person), tokens.info)
                        } else if issue.state == "open" {
                            (Some(Icon::Circle), tokens.success)
                        } else {
                            (Some(Icon::Ok), tokens.text_faint)
                        };
                    let meta = format!(
                        "{} · #{} · {} · {}{}",
                        issue.repository_name,
                        issue.number,
                        issue.author,
                        if issue.assignees.is_empty() {
                            "Unassigned".to_string()
                        } else {
                            format!("Assigned to {}", issue.assignees.join(", "))
                        },
                        issue
                            .milestone
                            .as_ref()
                            .map(|milestone| format!(" · {milestone}"))
                            .unwrap_or_default()
                    );
                    let trailing = components::short_time(issue.updated_at);
                    let response = ui
                        .push_id(navigation::work_key_id(&key), |ui| {
                            components::cluster_row(
                                ui,
                                tokens,
                                &issue.title,
                                &meta,
                                &trailing,
                                selected,
                                Some(Icon::Issue),
                                tokens.info,
                                status_icon,
                                status_color,
                            )
                        })
                        .inner;
                    if response.clicked() {
                        state.selected_pr = None;
                        state.pr_detail = None;
                        state.selected_detail = Load::Idle;
                        state.detail_last_good = None;
                        state.issue_detail = Load::Idle;
                        navigation::open_item(state, key, crate::state::DetailTab::Overview);
                    }
                    ui.add_space(4.0 * tokens.scale);
                }
            });
    }
    if state.issue_composer_open {
        issue_composer(ui, state, tokens, service, runtime, tx);
    }
}

fn issue_composer(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let live_repos: Vec<Repository> = state
        .bootstrap
        .repositories
        .iter()
        .filter(|repo| repo.origin == DataOrigin::GitHub)
        .cloned()
        .collect();
    let mut close = false;
    let mut review = false;
    let mut submit = false;
    components::centered_modal(ui.ctx(), tokens, 620.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("New GitHub issue")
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
        ui.label(
            RichText::new("The destination is fixed while this composer is open. Draft text stays if submission fails.")
                .size(tokens.micro())
                .color(tokens.text_muted),
        );
        let target = resolve_composer_target(state);
        let target_repo = target
            .as_ref()
            .and_then(|id| live_repos.iter().find(|repo| &repo.id == id));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Destination")
                    .size(tokens.meta())
                    .color(tokens.text_faint),
            );
            if let Some(repo) = target_repo {
                components::badge(ui, tokens, &repo.full_name, tokens.info);
            } else {
                components::badge(ui, tokens, "destination unavailable", tokens.danger);
            }
            egui::ComboBox::from_id_salt("issue_composer_destination")
                .selected_text(
                    target_repo
                        .map(|repo| repo.full_name.as_str())
                        .unwrap_or("Choose a live repository"),
                )
                .show_ui(ui, |ui| {
                    for repo in &live_repos {
                        if ui
                            .selectable_label(
                                target.as_deref() == Some(repo.id.as_str()),
                                &repo.full_name,
                            )
                            .clicked()
                        {
                            state.issue_repository = Some(repo.id.clone());
                            state.issue_composer_target = Some(repo.id.clone());
                        }
                    }
                });
        });
        if target.is_none() {
            ui.label(
                RichText::new(
                    "Only live GitHub repositories can receive new issues. Demo data is read-only.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        }
        ui.add(
            egui::TextEdit::singleline(&mut state.issue_title)
                .id(egui::Id::new("issue_composer_title"))
                .hint_text("Issue title")
                .desired_width(f32::INFINITY),
        );
        ui.add(
            egui::TextEdit::multiline(&mut state.issue_body)
                .id(egui::Id::new("issue_composer_body"))
                .hint_text("Describe the problem and evidence")
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.issue_labels)
                .hint_text("labels, comma separated")
                .desired_width(240.0),
        );
        if let Some(error) = &state.issue_composer_error {
            ui.label(
                RichText::new(error)
                    .size(tokens.micro())
                    .color(tokens.danger),
            );
        }
        let permitted = state.bootstrap.permissions.modify_github;
        if !permitted {
            ui.label(
                RichText::new(
                    "GitHub writes are denied by policy. Enable Modify GitHub resources in Settings before creating an issue.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        }
        if !state.issue_composer_confirm {
            ui.horizontal(|ui| {
                if components::button(ui, tokens, "Cancel").clicked() {
                    close = true;
                }
                let enabled =
                    permitted && target_repo.is_some() && !state.issue_title.trim().is_empty();
                ui.add_enabled_ui(enabled, |ui| {
                    if components::primary_button(ui, tokens, "Review & create").clicked() {
                        review = true;
                    }
                });
            });
        } else {
            components::inset(tokens).show(ui, |ui| {
                components::kv(
                    ui,
                    tokens,
                    "Destination",
                    target_repo
                        .map(|repo| repo.full_name.as_str())
                        .unwrap_or("—"),
                );
                components::kv(ui, tokens, "Title", &state.issue_title);
                components::kv(
                    ui,
                    tokens,
                    "Labels",
                    if state.issue_labels.trim().is_empty() {
                        "none"
                    } else {
                        &state.issue_labels
                    },
                );
                components::kv(ui, tokens, "Visibility", "Public GitHub issue");
            });
            ui.label(
                RichText::new("Type create to confirm this external mutation.")
                    .size(tokens.micro())
                    .color(tokens.warning),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.confirm_text)
                    .hint_text("create")
                    .desired_width(160.0),
            );
            ui.horizontal(|ui| {
                if components::button(ui, tokens, "Back to edit").clicked() {
                    state.issue_composer_confirm = false;
                    state.confirm_text.clear();
                }
                let typed_ok = state.confirm_text.trim() == "create";
                ui.add_enabled_ui(typed_ok, |ui| {
                    if components::primary_button(ui, tokens, "Create issue").clicked() {
                        submit = true;
                    }
                });
            });
        }
    });
    if close {
        state.issue_composer_open = false;
        state.issue_composer_confirm = false;
        state.confirm_text.clear();
    }
    if review {
        state.issue_composer_confirm = true;
        state.confirm_text.clear();
    }
    if submit
        && let Some(repo_id) = resolve_composer_target(state)
        && composer_target_is_live(state)
    {
        let title = state.issue_title.trim().to_owned();
        let body = state.issue_body.clone();
        let labels: Vec<String> = state
            .issue_labels
            .split(',')
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(str::to_string)
            .collect();
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            match service
                .create_issue(&repo_id, &title, &body, &labels, true)
                .await
            {
                Ok(()) => {
                    let _ = tx.send(UiEvent::IssueCreated);
                    let _ = tx.send(UiEvent::Toast(
                        "Issue created on GitHub. Refresh the cache to include it.".into(),
                    ));
                    let _ = tx.send(UiEvent::BootstrapRefreshed);
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(format!(
                        "Issue creation failed; draft preserved: {}",
                        error.user_message()
                    )));
                }
            }
        });
    }
}

#[cfg(test)]
pub fn test_repo(id: &str, full_name: &str, origin: DataOrigin) -> Repository {
    let (owner, name) = full_name.split_once('/').unwrap_or(("acme", full_name));
    Repository {
        id: id.into(),
        account_id: "account-1".into(),
        owner: owner.into(),
        name: name.into(),
        full_name: full_name.into(),
        description: None,
        default_branch: "main".into(),
        private: false,
        archived: false,
        stars: 0,
        open_issues: 0,
        html_url: format!("https://github.com/{full_name}"),
        language: None,
        pushed_at: None,
        updated_at: chrono::Utc::now(),
        favorite: false,
        workspace: None,
        origin,
    }
}
