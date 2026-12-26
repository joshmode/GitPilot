//! Commits: cached commit list with commit-specific detail and diff evidence.

use crate::components;
use crate::icons::{self, Icon};
use crate::screens::diff_view;
use crate::state::{DiffMode, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, Commit};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn commits_key(repository_id: Option<&str>) -> String {
    repository_id.unwrap_or("all").to_string()
}

pub fn request_commits(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let repository_id = state.repository_scope.clone();
    let key = commits_key(repository_id.as_deref());
    let request_id = state.next_request();
    state.commits_request_id = request_id;
    state.commits_request_key = key.clone();
    state.commits_key = key.clone();
    state.commits_requested = false;
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        match service.commits(repository_id.as_deref(), 100).await {
            Ok(commits) => {
                let _ = tx.send(UiEvent::CommitsLoaded {
                    request_id,
                    key,
                    rows: commits,
                });
            }
            Err(error) => {
                let _ = tx.send(UiEvent::CommitsFailed {
                    request_id,
                    key,
                    message: error.user_message(),
                });
            }
        }
    });
}

pub fn request_commit_detail(
    state: &mut UiState,
    commit_id: &str,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let request_id = state.next_request();
    state.commit_detail_request_id = request_id;
    state.commit_detail_request_key = commit_id.to_string();
    state.commit_detail_key = commit_id.to_string();
    state.selected_commit = Some(commit_id.to_string());
    state.commit_files.clear();
    state.selected_commit_detail = None;
    let id = commit_id.to_string();
    let key = commit_id.to_string();
    let service = Arc::clone(service);
    let tx = tx.clone();
    runtime.spawn(async move {
        let detail = service.commit_detail(&id).await.ok().map(Box::new);
        let files = service.commit_files(&id).await.unwrap_or_default();
        let _ = tx.send(UiEvent::CommitDetailFor {
            request_id,
            key,
            detail,
            files,
        });
    });
}

pub fn show(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let current_key = commits_key(state.repository_scope.as_deref());
    if state.commits_key != current_key {
        state.commits.clear();
        state.commits_key = current_key.clone();
        state.commits_requested = false;
        state.commits_request_key.clear();
    }
    if !state.commits_requested && state.commits_request_key != current_key {
        request_commits(state, service, runtime, tx);
    }
    components::page_header(
        ui,
        tokens,
        "Commits",
        "Cached commit metadata, comparison and commit-specific diff evidence",
        |ui| {
            if components::button(ui, tokens, "Refresh").clicked() {
                state.commits_requested = false;
                state.commits_request_key.clear();
                request_commits(state, service, runtime, tx);
            }
            ui.label(
                RichText::new("Read-only Git semantics")
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
        },
    );
    ui.horizontal_wrapped(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.commit_search)
                .id(egui::Id::new("active_filter"))
                .hint_text("Search commit message, SHA or author")
                .desired_width(320.0 * tokens.scale),
        );
        if state.request_filter_focus {
            response.request_focus();
            state.request_filter_focus = false;
        }
        ui.label(
            RichText::new(format!("{} commits cached", state.commits.len()))
                .size(tokens.meta())
                .color(tokens.text_faint),
        );
    });
    components::divider(ui, tokens);
    components::inset(tokens).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Compare")
                    .size(tokens.micro())
                    .strong()
                    .color(tokens.text_faint),
            );
            ui.add(
                egui::TextEdit::singleline(&mut state.commit_compare_left)
                    .hint_text("base ref or SHA")
                    .desired_width(150.0 * tokens.scale),
            );
            icons::draw(ui, Icon::Arrow, 15.0 * tokens.scale, tokens.text_faint);
            ui.add(
                egui::TextEdit::singleline(&mut state.commit_compare_right)
                    .hint_text("head ref or SHA")
                    .desired_width(150.0 * tokens.scale),
            );
            if components::button(ui, tokens, "Compare via local Git").clicked() {
                if let Some(local) = state.local_repos.first().cloned() {
                    let left = state.commit_compare_left.clone();
                    let right = state.commit_compare_right.clone();
                    let tx = tx.clone();
                    runtime.spawn(async move {
                        let cancel = tokio_util::sync::CancellationToken::new();
                        match gitpilot_core::local_git::LocalGit::compare(
                            &local.path,
                            &left,
                            &right,
                            &cancel,
                        )
                        .await
                        {
                            Ok(diff) => {
                                let _ = tx.send(UiEvent::CompareResult(diff));
                            }
                            Err(error) => {
                                let _ = tx.send(UiEvent::Error(error.user_message()));
                            }
                        }
                    });
                } else {
                    state.error =
                        Some("Connect a local repository before comparing revisions.".into());
                }
            }
            if components::button(ui, tokens, "Compare via GitHub").clicked() {
                if let Some(repo) = state
                    .repository_scope
                    .as_ref()
                    .and_then(|id| {
                        state.bootstrap.repositories.iter().find(|repo| {
                            &repo.id == id && repo.origin == gitpilot_core::DataOrigin::GitHub
                        })
                    })
                    .cloned()
                {
                    let left = state.commit_compare_left.clone();
                    let right = state.commit_compare_right.clone();
                    let service = Arc::clone(service);
                    let tx = tx.clone();
                    runtime.spawn(async move {
                        match service.github_compare(&repo.id, &left, &right).await {
                            Ok(value) => {
                                let _ = tx.send(UiEvent::CompareResult(format!(
                                    "GitHub compare {}...{}\n{}",
                                    left, right, value
                                )));
                            }
                            Err(error) => {
                                let _ = tx.send(UiEvent::Error(error.user_message()));
                            }
                        }
                    });
                } else {
                    state.error = Some("Select a live GitHub repository scope to compare.".into());
                }
            }
        });
    });
    if let Some(result) = state.compare_result.clone() {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Comparison")
                        .size(tokens.small())
                        .strong()
                        .color(tokens.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if components::button(ui, tokens, "Clear").clicked() {
                        state.compare_result = None;
                    }
                });
            });
            egui::ScrollArea::both()
                .id_salt("commit_compare_scroll")
                .max_height(160.0 * tokens.scale)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(&result)
                            .monospace()
                            .size(tokens.micro())
                            .color(tokens.text_muted),
                    );
                });
        });
        ui.add_space(6.0);
    }
    if state.commits_request_key == current_key
        && !state.commits_requested
        && state.commits_request_id != 0
    {
        components::loading(ui, tokens, "Loading commits from the local cache");
        return;
    }
    let needle = state.commit_search.trim().to_ascii_lowercase();
    let visible: Vec<Commit> = state
        .commits
        .iter()
        .filter(|commit| {
            needle.is_empty()
                || commit.message.to_ascii_lowercase().contains(&needle)
                || commit.sha.to_ascii_lowercase().contains(&needle)
                || commit.author_name.to_ascii_lowercase().contains(&needle)
                || commit
                    .author_login
                    .as_deref()
                    .is_some_and(|login| login.to_ascii_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    if visible.is_empty() {
        components::empty_state(
            ui,
            tokens,
            if state.commits.is_empty() {
                "No commits cached"
            } else {
                "No commits match"
            },
            if state.commits.is_empty() {
                "Synchronize a live repository or switch scope to populate commit history."
            } else {
                "Clear the commit search to see cached commits."
            },
            None,
        );
        return;
    }
    let wide = ui.available_width() >= 860.0 * tokens.scale;
    if wide {
        ui.horizontal_top(|ui| {
            let list_width = (ui.available_width() * 0.4).max(280.0 * tokens.scale);
            ui.allocate_ui_with_layout(
                egui::vec2(list_width, ui.available_height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("commit_list")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for commit in &visible {
                                commit_row(ui, state, tokens, commit, service, runtime, tx);
                            }
                        });
                },
            );
            ui.add_space(12.0 * tokens.scale);
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.available_height()),
                Layout::top_down(Align::LEFT),
                |ui| commit_detail_pane(ui, state, tokens),
            );
        });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("commit_narrow_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for commit in &visible {
                    commit_row(ui, state, tokens, commit, service, runtime, tx);
                }
                commit_detail_pane(ui, state, tokens);
            });
    }
}

fn commit_row(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    commit: &Commit,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let mut open = false;
    let mut explain = false;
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
                    .strong()
                    .color(tokens.text),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} · {} · +{} −{}",
                    commit.author_name,
                    components::short_time(commit.committed_at),
                    commit.additions,
                    commit.deletions
                ))
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
            ui.label(
                RichText::new(&commit.repository_name)
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
            if let Some(verification) = &commit.verification {
                components::badge(ui, tokens, verification, tokens.success);
            }
            if let Some(pr) = commit.pr_number {
                components::badge(ui, tokens, &format!("PR #{pr}"), tokens.accent);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::button(ui, tokens, "Explain").clicked() {
                    explain = true;
                }
                if components::button(ui, tokens, "Open").clicked() {
                    open = true;
                }
            });
        });
    });
    if open {
        request_commit_detail(state, &commit.id, service, runtime, tx);
    }
    if explain {
        let id = commit.id.clone();
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            let cancel = tokio_util::sync::CancellationToken::new();
            match service.explain_commit(&id, &cancel).await {
                Ok(explanation) => {
                    let _ = tx.send(UiEvent::Explanation(explanation));
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }
    ui.add_space(4.0 * tokens.scale);
}

fn commit_detail_pane(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens) {
    let Some(detail) = state.selected_commit_detail.clone() else {
        if state.selected_commit.is_some() {
            components::loading(ui, tokens, "Loading commit detail and diff");
        } else {
            components::wrapped_text(
                ui,
                tokens,
                "Select a commit to inspect its metadata and commit-specific diff.",
                tokens.font_small(),
                tokens.text_muted,
                ui.available_width(),
            );
        }
        return;
    };
    components::section_header(
        ui,
        tokens,
        &detail.sha.chars().take(12).collect::<String>(),
        Some(&format!(
            "{} · {} · +{} −{} · {} file(s) cached",
            detail.author_name,
            components::short_time(detail.committed_at),
            detail.additions,
            detail.deletions,
            state.commit_files.len()
        )),
    );
    if let Some(parent) = detail.parents.first() {
        components::kv(
            ui,
            tokens,
            "Parent",
            &parent.chars().take(12).collect::<String>(),
        );
    }
    if let Some(pr) = detail.pr_number {
        components::kv(ui, tokens, "Pull request", &format!("#{pr}"));
    }
    if let Some(verification) = &detail.verification {
        components::kv(ui, tokens, "Verification", verification);
    }
    if !detail.html_url.is_empty()
        && components::button(ui, tokens, "Open commit on GitHub").clicked()
    {
        let _ = webbrowser::open(&detail.html_url);
    }
    components::divider(ui, tokens);
    if state.commit_files.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No diff cached for this commit",
            "The diff is fetched only when a commit is explicitly opened. Missing patches are not inferred.",
            None,
        );
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.diff_mode, DiffMode::Unified, "Unified");
        ui.selectable_value(&mut state.diff_mode, DiffMode::SideBySide, "Split");
        ui.checkbox(&mut state.diff_ignore_whitespace, "Hide whitespace-only");
    });
    for file in state.commit_files.clone() {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(&file.path)
                    .monospace()
                    .size(tokens.meta())
                    .color(tokens.text),
            );
            ui.label(
                RichText::new(format!("+{} −{}", file.additions, file.deletions))
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
        });
        if file.binary {
            ui.label(
                RichText::new("Binary file · no text patch")
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
        } else if file.hunks.is_empty() {
            ui.label(
                RichText::new("Patch missing for this file")
                    .size(tokens.micro())
                    .color(tokens.warning),
            );
        } else {
            diff_view::render_diff(ui, tokens, state, &file, state.diff_mode);
        }
        ui.add_space(4.0 * tokens.scale);
    }
    let _ = Align::LEFT;
}

#[cfg(test)]
mod secondary_ui_tests {
    use crate::state::{Load, UiState};

    fn state() -> UiState {
        UiState::from_bootstrap(gitpilot_core::Bootstrap {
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
        })
    }

    #[test]
    fn secondary_ui_late_commit_response_is_ignored() {
        let mut st = state();
        st.commits_request_id = 5;
        st.commits_request_key = "repo-b".into();
        assert!(crate::state::commits_event_matches(&st, 5, "repo-b"));
        assert!(!crate::state::commits_event_matches(&st, 5, "repo-a"));
        assert!(!crate::state::commits_event_matches(&st, 4, "repo-b"));
        st.selected_commit = Some("commit-b".into());
        st.commit_detail_request_id = 9;
        st.commit_detail_request_key = "commit-b".into();
        assert!(crate::state::commit_detail_event_matches(
            &st, 9, "commit-b"
        ));
        // Late response for the previously selected commit is ignored.
        st.selected_commit = Some("commit-a".into());
        assert!(!crate::state::commit_detail_event_matches(
            &st, 9, "commit-b"
        ));
        let _ = Load::<()>::Idle;
    }
}
