use crate::components;
use crate::icons::Icon;
use crate::screens::project_board;
use crate::state::{UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, DataOrigin};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn show(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    if !state.milestones_requested {
        state.milestones_requested = true;
        let service = Arc::clone(service);
        let tx = tx.clone();
        let repositories = state.bootstrap.repositories.clone();
        runtime.spawn(async move {
            let mut rows = Vec::new();
            for repo in repositories {
                if let Ok(milestones) = service.store.milestones(&repo.id).await {
                    for milestone in milestones {
                        rows.push((repo.full_name.clone(), milestone));
                    }
                }
            }
            let _ = tx.send(UiEvent::Milestones(rows));
        });
    }
    let mut open_group_flow = false;
    let mut open_settings = false;
    let mut open_setup = false;
    let mut enqueue_sync = false;
    let mut navigate_issues = false;
    components::page_header(
        ui,
        tokens,
        "Projects",
        "Read-only GitHub project snapshots, milestones and repository groups",
        |ui| {
            components::badge(ui, tokens, "Read only", tokens.text_muted);
            if components::button(ui, tokens, "Group repositories").clicked() {
                open_group_flow = true;
            }
        },
    );
    ui.horizontal_wrapped(|ui| {
        for (index, label) in [
            (0u8, "GitHub projects"),
            (1, "Milestones"),
            (2, "Repository groups"),
        ] {
            if ui
                .selectable_label(state.projects_tab == index, label)
                .clicked()
            {
                state.projects_tab = index;
            }
        }
    });
    components::divider(ui, tokens);
    match state.projects_tab {
        0 => {
            if state.bootstrap.github_projects.is_empty() {
                let has_live = state
                    .bootstrap
                    .repositories
                    .iter()
                    .any(|repo| repo.origin == DataOrigin::GitHub);
                components::empty_state(
                    ui,
                    tokens,
                    "No projects cached",
                    if has_live {
                        "Synchronize live repositories to request Projects v2 metadata (up to 100 items per project). A missing cache may also mean the token lacks Projects access."
                    } else {
                        "No projects are available in demo data. Connect GitHub and grant Projects v2 read access to load real projects."
                    },
                    None,
                );
                ui.horizontal_wrapped(|ui| {
                    if has_live
                        && components::primary_button(ui, tokens, "Sync live repositories")
                            .clicked()
                    {
                        enqueue_sync = true;
                    }
                    if components::button(ui, tokens, "Access settings").clicked() {
                        open_settings = true;
                    }
                    if !has_live && components::button(ui, tokens, "Open Setup").clicked() {
                        open_setup = true;
                    }
                });
            } else {
                let projects = state.bootstrap.github_projects.clone();
                if state
                    .selected_project_id
                    .as_ref()
                    .is_none_or(|id| !projects.iter().any(|project| &project.id == id))
                {
                    state.selected_project_id =
                        project_board::default_project(&projects).map(|project| project.id.clone());
                    state.selected_project_item = None;
                    state.project_repo_filter = None;
                }
                let Some(project) =
                    project_board::select_project(&projects, state.selected_project_id.as_deref())
                        .cloned()
                else {
                    return;
                };
                if state.selected_project_id.as_deref() != Some(project.id.as_str()) {
                    state.selected_project_id = Some(project.id.clone());
                    state.selected_project_item = None;
                    state.project_repo_filter = None;
                }
                // Load cached PRs/issues for verified-account item matching
                // once per selected project.
                if state.project_cache_key.as_deref() != Some(project.id.as_str()) {
                    state.project_cache_key = Some(project.id.clone());
                    state.project_cached_prs.clear();
                    state.project_cached_issues.clear();
                    let service = Arc::clone(service);
                    let tx = tx.clone();
                    let key = project.id.clone();
                    runtime.spawn(async move {
                        let prs = service
                            .store
                            .pull_requests(&gitpilot_core::PrFilter {
                                limit: 500,
                                ..Default::default()
                            })
                            .await
                            .unwrap_or_default();
                        let issues = service.store.issues(None, false).await.unwrap_or_default();
                        let _ = tx.send(UiEvent::ProjectCached { key, prs, issues });
                    });
                }
                // Project selector by account + ID (independent of repo scope).
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Project")
                            .size(tokens.meta())
                            .color(tokens.text_faint),
                    );
                    egui::ComboBox::from_id_salt("project_selector")
                        .selected_text(project_board::account_label(&project))
                        .width((360.0 * tokens.scale).min(ui.available_width() - 80.0))
                        .show_ui(ui, |ui| {
                            for candidate in &projects {
                                let label = format!(
                                    "{} · {}{}",
                                    project_board::account_label(candidate),
                                    components::short_time(candidate.synced_at),
                                    if candidate.closed { " · closed" } else { "" }
                                );
                                if ui
                                    .selectable_label(candidate.id == project.id, label)
                                    .clicked()
                                {
                                    state.selected_project_id = Some(candidate.id.clone());
                                    state.selected_project_item = None;
                                    state.project_repo_filter = None;
                                }
                            }
                        });
                    if project.closed {
                        components::badge(ui, tokens, "closed", tokens.text_faint);
                    }
                });
                ui.add_space(6.0 * tokens.scale);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(&project.title)
                            .size(tokens.detail())
                            .strong()
                            .color(tokens.text),
                    );
                    ui.label(
                        RichText::new(format!("#{}", project.number))
                            .monospace()
                            .size(tokens.meta())
                            .color(tokens.text_faint),
                    );
                    components::badge(
                        ui,
                        tokens,
                        &format!(
                            "{} loaded · limited snapshot up to {}",
                            project.items.len(),
                            project_board::PROJECT_ITEM_SNAPSHOT_LIMIT
                        ),
                        tokens.info,
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · synced {}",
                            project.owner_login,
                            components::short_time(project.synced_at)
                        ))
                        .size(tokens.meta())
                        .color(tokens.text_muted),
                    );
                    if components::text_button(ui, tokens, "Open on GitHub").clicked() {
                        let _ = webbrowser::open(&project.url);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if components::button(ui, tokens, "Board").clicked() {
                        state.project_board_view = true;
                    }
                    if components::button(ui, tokens, "List").clicked() {
                        state.project_board_view = false;
                    }
                    components::badge(
                        ui,
                        tokens,
                        if state.project_board_view {
                            "Board"
                        } else {
                            "List"
                        },
                        tokens.accent,
                    );
                    let filter_label = state
                        .project_repo_filter
                        .as_deref()
                        .unwrap_or("All repositories");
                    egui::ComboBox::from_id_salt("project_repo_filter")
                        .selected_text(filter_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    state.project_repo_filter.is_none(),
                                    "All repositories",
                                )
                                .clicked()
                            {
                                state.project_repo_filter = None;
                            }
                            for repo in project_board::filterable_repositories(
                                &project,
                                &state.bootstrap.repositories,
                            ) {
                                if ui
                                    .selectable_label(
                                        state.project_repo_filter.as_deref()
                                            == Some(repo.full_name.as_str()),
                                        &repo.full_name,
                                    )
                                    .clicked()
                                {
                                    state.project_repo_filter = Some(repo.full_name.clone());
                                }
                            }
                        });
                    ui.label(
                        RichText::new("Grouping: Status or state")
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                    );
                });
                ui.add_space(4.0 * tokens.scale);
                let filtered = project_board::lanes_filtered(
                    &project,
                    &state.bootstrap.repositories,
                    state.project_repo_filter.as_deref(),
                );
                if project.items.is_empty() {
                    components::empty_state(
                        ui,
                        tokens,
                        "No cached items in this project",
                        "The project name, source and sync time remain visible. Sync live repositories or verify Projects access to refresh items.",
                        None,
                    );
                    ui.horizontal_wrapped(|ui| {
                        if components::button(ui, tokens, "Sync live repositories").clicked() {
                            enqueue_sync = true;
                        }
                        if components::button(ui, tokens, "Access settings").clicked() {
                            open_settings = true;
                        }
                    });
                } else if filtered.is_empty() {
                    components::empty_state(
                        ui,
                        tokens,
                        "No cached items in this repository filter",
                        "Drafts without a repository appear only under All repositories. Clear the repo filter to see every cached item.",
                        None,
                    );
                    if components::button(ui, tokens, "Clear repository filter").clicked() {
                        state.project_repo_filter = None;
                    }
                } else if state.project_board_view {
                    egui::ScrollArea::horizontal()
                        .id_salt("project_board_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                for (lane, members) in &filtered {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(240.0 * tokens.scale, ui.available_height()),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(lane)
                                                        .size(tokens.small())
                                                        .strong()
                                                        .color(tokens.text),
                                                );
                                                ui.label(
                                                    RichText::new(members.len().to_string())
                                                        .size(tokens.micro())
                                                        .color(tokens.text_faint),
                                                );
                                            });
                                            egui::ScrollArea::vertical()
                                                .id_salt(("project_lane", lane.as_str()))
                                                .max_height(460.0 * tokens.scale)
                                                .show(ui, |ui| {
                                                    for index in members {
                                                        project_item_row(
                                                            ui, state, tokens, &project, *index,
                                                        );
                                                    }
                                                });
                                        },
                                    );
                                    ui.add_space(10.0 * tokens.scale);
                                }
                            });
                        });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("project_list_scroll")
                        .max_height(480.0 * tokens.scale)
                        .show(ui, |ui| {
                            for (_, members) in &filtered {
                                for index in members {
                                    project_item_row(ui, state, tokens, &project, *index);
                                }
                            }
                        });
                }
                ui.add_space(6.0 * tokens.scale);
                ui.label(
                    RichText::new(
                        "Read-only snapshot · up to 100 cached items per project · no status writes, drag handles or inferred dates",
                    )
                    .size(tokens.micro())
                    .color(tokens.text_faint),
                );
                if let Some(item) = state
                    .selected_project_item
                    .as_ref()
                    .and_then(|id| project.items.iter().find(|item| &item.id == id))
                    .cloned()
                {
                    ui.add_space(6.0 * tokens.scale);
                    components::panel(tokens).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&item.title)
                                    .size(tokens.headline())
                                    .strong()
                                    .color(tokens.text),
                            );
                            components::badge(
                                ui,
                                tokens,
                                if item.state.trim().is_empty() {
                                    project_board::UNKNOWN_LANE
                                } else {
                                    &item.state
                                },
                                tokens.info,
                            );
                        });
                        components::kv(ui, tokens, "Kind", &item.content_type);
                        components::kv(
                            ui,
                            tokens,
                            "Repository",
                            item.repository_name.as_deref().unwrap_or("Draft · no repository"),
                        );
                        components::kv(
                            ui,
                            tokens,
                            "Updated",
                            &item
                                .updated_at
                                .map(components::short_time)
                                .unwrap_or_else(|| "Unavailable".into()),
                        );
                        match project_board::match_cached_item(
                            &project,
                            &item,
                            &state.bootstrap.repositories,
                            &state.project_cached_prs,
                            &state.project_cached_issues,
                        ) {
                            Some(project_board::CachedMatch::PullRequest(link))
                            | Some(project_board::CachedMatch::Issue(link)) => {
                                if components::primary_button(
                                    ui,
                                    tokens,
                                    &format!("Open cached #{}", link.number),
                                )
                                .clicked()
                                {
                                    crate::navigation::open_item(
                                        state,
                                        link.key.clone(),
                                        crate::state::DetailTab::Overview,
                                    );
                                }
                            }
                            None => {
                                ui.label(
                                    RichText::new(
                                        "Read-only preview · no verified cached PR or issue match; assignees and checks are not inferred.",
                                    )
                                    .size(tokens.micro())
                                    .color(tokens.text_faint),
                                );
                            }
                        }
                        if let Some(url) = &item.url
                            && components::button(ui, tokens, "Open source on GitHub").clicked()
                        {
                            let _ = webbrowser::open(url);
                        }
                    });
                }
            }
        }
        1 => {
            if state.milestones.is_empty() {
                components::empty_state(
                    ui,
                    tokens,
                    "No milestones cached",
                    "Milestone data is unavailable for the current repositories. Issue links remain available under Issues.",
                    None,
                );
                if components::button(ui, tokens, "View issues").clicked() {
                    navigate_issues = true;
                }
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("project_milestones_scroll")
                    .max_height(520.0 * tokens.scale)
                    .show(ui, |ui| {
                        for (repo, milestone) in &state.milestones {
                            components::inset(tokens).show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(&milestone.title)
                                            .size(tokens.small())
                                            .strong()
                                            .color(tokens.text),
                                    );
                                    components::badge(ui, tokens, repo, tokens.text_faint);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} open · {} closed",
                                            milestone.open_issues, milestone.closed_issues
                                        ))
                                        .size(tokens.micro())
                                        .color(tokens.text_muted),
                                    );
                                    match project_board::milestone_progress(Some(milestone)) {
                                        project_board::MilestoneProgress::NoIssues => {
                                            components::badge(
                                                ui,
                                                tokens,
                                                "No issues",
                                                tokens.text_faint,
                                            )
                                        }
                                        project_board::MilestoneProgress::Unavailable => {
                                            components::badge(
                                                ui,
                                                tokens,
                                                "Unavailable",
                                                tokens.warning,
                                            )
                                        }
                                        project_board::MilestoneProgress::Ratio(ratio) => {
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(
                                                    120.0 * tokens.scale,
                                                    6.0 * tokens.scale,
                                                ),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                rect,
                                                egui::CornerRadius::same(3),
                                                tokens.border,
                                            );
                                            let filled = egui::Rect::from_min_size(
                                                rect.min,
                                                egui::vec2(rect.width() * ratio, rect.height()),
                                            );
                                            ui.painter().rect_filled(
                                                filled,
                                                egui::CornerRadius::same(3),
                                                tokens.accent,
                                            );
                                            ui.label(
                                                RichText::new(format!("{:.0}%", ratio * 100.0))
                                                    .size(tokens.micro())
                                                    .color(tokens.text_muted),
                                            );
                                        }
                                    }
                                    if let Some(due) = milestone.due_on {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "due {}",
                                                        due.format("%b %d")
                                                    ))
                                                    .size(tokens.micro())
                                                    .color(if due < chrono::Utc::now() {
                                                        tokens.danger
                                                    } else {
                                                        tokens.text_faint
                                                    }),
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                            ui.add_space(4.0 * tokens.scale);
                        }
                    });
            }
            ui.add_space(4.0 * tokens.scale);
            ui.label(
                RichText::new(
                    "Milestone ratios use GitHub-reported open/closed issue counts and stay separate from project board status.",
                )
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
        }
        _ => {
            let mut groups: BTreeMap<String, Vec<_>> = BTreeMap::new();
            for repo in &state.bootstrap.repositories {
                groups
                    .entry(repo.workspace.clone().unwrap_or_else(|| "Ungrouped".into()))
                    .or_default()
                    .push(repo.clone());
            }
            if groups.is_empty() {
                components::empty_state(
                    ui,
                    tokens,
                    "No repositories to group",
                    "Connect GitHub or open the demo workspace first.",
                    None,
                );
            }
            egui::ScrollArea::vertical()
                .id_salt("project_groups_scroll")
                .max_height(520.0 * tokens.scale)
                .show(ui, |ui| {
                    for (name, repos) in groups {
                        components::panel(tokens).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(&name)
                                        .size(tokens.headline())
                                        .strong()
                                        .color(tokens.text),
                                );
                                components::badge(
                                    ui,
                                    tokens,
                                    &format!("{} repos", repos.len()),
                                    tokens.info,
                                );
                            });
                            for repo in repos {
                                ui.horizontal_wrapped(|ui| {
                                    components::status_dot(
                                        ui,
                                        if repo.origin == DataOrigin::Demo {
                                            tokens.warning
                                        } else {
                                            tokens.success
                                        },
                                    );
                                    ui.label(
                                        RichText::new(&repo.full_name)
                                            .size(tokens.small())
                                            .color(tokens.text),
                                    );
                                    components::origin_badge(ui, tokens, repo.origin.clone());
                                    if components::text_button(ui, tokens, "Group").clicked() {
                                        state.project_group_repo = Some(repo.id.clone());
                                        state.project_group_name =
                                            repo.workspace.clone().unwrap_or_default();
                                    }
                                });
                            }
                        });
                        ui.add_space(5.0 * tokens.scale);
                    }
                });
        }
    }
    if open_group_flow {
        state.project_group_repo = state.repository_scope.clone().or_else(|| {
            state
                .bootstrap
                .repositories
                .first()
                .map(|repo| repo.id.clone())
        });
        state.project_group_name = state
            .project_group_repo
            .as_ref()
            .and_then(|id| {
                state
                    .bootstrap
                    .repositories
                    .iter()
                    .find(|repo| &repo.id == id)
                    .and_then(|repo| repo.workspace.clone())
            })
            .unwrap_or_default();
    }
    if let Some(repo_id) = state.project_group_repo.clone() {
        let mut name = state.project_group_name.clone();
        let mut save = false;
        let mut clear = false;
        let mut close = false;
        components::centered_modal(ui.ctx(), tokens, 460.0, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Group repository")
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
                RichText::new("Grouping edits local repository membership only. No GitHub project or repository metadata is changed.")
                    .size(tokens.meta())
                    .color(tokens.text_muted),
            );
            egui::ComboBox::from_id_salt("project_group_repo_picker")
                .selected_text(
                    state
                        .bootstrap
                        .repositories
                        .iter()
                        .find(|repo| repo.id == repo_id)
                        .map(|repo| repo.full_name.clone())
                        .unwrap_or_default(),
                )
                .show_ui(ui, |ui| {
                    for repo in &state.bootstrap.repositories {
                        if ui
                            .selectable_label(
                                repo.id == repo_id,
                                format!(
                                    "{} · {}",
                                    repo.full_name,
                                    repo.workspace.as_deref().unwrap_or("Ungrouped")
                                ),
                            )
                            .clicked()
                        {
                            state.project_group_repo = Some(repo.id.clone());
                            state.project_group_name = repo.workspace.clone().unwrap_or_default();
                        }
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut name)
                    .hint_text("Group name (leave blank to ungroup)")
                    .desired_width(f32::INFINITY),
            );
            state.project_group_name = name.clone();
            ui.horizontal(|ui| {
                if components::button(ui, tokens, "Cancel").clicked() {
                    close = true;
                }
                if components::button(ui, tokens, "Clear").clicked() {
                    clear = true;
                }
                if components::primary_button(ui, tokens, "Save").clicked() {
                    save = true;
                }
            });
        });
        if !close && (save || clear) {
            let value = if clear {
                None
            } else {
                let trimmed = state.project_group_name.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            };
            let service = Arc::clone(service);
            let tx = tx.clone();
            let repo_id = repo_id.clone();
            runtime.spawn(async move {
                match service
                    .store
                    .set_repository_workspace(&repo_id, value.as_deref())
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
            state.project_group_repo = None;
        } else if close {
            state.project_group_repo = None;
        }
    }
    if open_settings {
        state.screen = crate::nav::Screen::Settings;
    }
    if open_setup {
        state.screen = crate::nav::Screen::Onboarding;
    }
    if navigate_issues {
        state.screen = crate::nav::Screen::Issues;
    }
    if enqueue_sync {
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            match service.enqueue_sync().await {
                Ok(job_id) => {
                    let _ = tx.send(UiEvent::Toast(format!(
                        "Projects sync queued through the repository sync job ({job_id})."
                    )));
                    let _ = tx.send(UiEvent::BootstrapRefreshed);
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }
}

fn project_item_row(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    project: &gitpilot_core::GitHubProject,
    index: usize,
) {
    let Some(item) = project.items.get(index) else {
        return;
    };
    let selected = state.selected_project_item.as_deref() == Some(item.id.as_str());
    let repo = item.repository_name.as_deref().unwrap_or("Draft");
    let state_label = if item.state.trim().is_empty() {
        project_board::UNKNOWN_LANE
    } else {
        item.state.as_str()
    };
    let number_hint = item
        .url
        .as_deref()
        .and_then(|url| url.rsplit('/').next())
        .filter(|value| value.chars().all(|c| c.is_ascii_digit()))
        .map(|number| format!(" #{number}"))
        .unwrap_or_default();
    let meta = format!("{repo}{number_hint} · {state_label}");
    let trailing = item
        .updated_at
        .map(components::short_time)
        .unwrap_or_else(|| "—".into());
    let response = components::cluster_row(
        ui,
        tokens,
        &item.title,
        &meta,
        &trailing,
        selected,
        Some(if item.content_type == "PullRequest" {
            Icon::Pr
        } else if item.content_type == "DraftIssue" {
            Icon::File
        } else {
            Icon::Issue
        }),
        if selected {
            tokens.accent
        } else {
            tokens.text_muted
        },
        None,
        tokens.text_faint,
    );
    if response.clicked() {
        state.selected_project_item = Some(item.id.clone());
    }
    ui.add_space(3.0 * tokens.scale);
}

pub fn activity(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let live_release_target = release_target_repo(state);
    let workspace_scope_label = activity_scope_label(state);
    components::page_header(
        ui,
        tokens,
        "Activity & releases",
        "Workspace-wide brief, recent events and guarded release reports",
        |ui| {
            ui.label(
                RichText::new(&workspace_scope_label)
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
            if components::button(ui, tokens, "Export brief").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                let data_dir = state.bootstrap.data_dir.clone();
                runtime.spawn(async move {
                    match service.export_project_brief(&data_dir).await {
                        Ok(path) => {
                            let _ = tx.send(UiEvent::Toast(format!(
                                "Project brief exported to {}",
                                path.display()
                            )));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
            if components::button(ui, tokens, "Generate project brief").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    match service.project_brief().await {
                        Ok(brief) => {
                            let _ = tx.send(UiEvent::Brief(brief));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
            ui.add_enabled_ui(live_release_target.is_some(), |ui| {
                if components::button(ui, tokens, "Generate release report").clicked()
                    && let Some(repo) = live_release_target.clone()
                {
                    let service = Arc::clone(service);
                    let tx = tx.clone();
                    runtime.spawn(async move {
                        match service.release_report(&repo).await {
                            Ok(report) => {
                                let _ = tx.send(UiEvent::ReleaseReport(Box::new(report)));
                            }
                            Err(error) => {
                                let _ = tx.send(UiEvent::Error(error.user_message()));
                            }
                        }
                    });
                }
                if components::button(ui, tokens, "Publish draft…").clicked()
                    && let Some(repo) = live_release_target.clone()
                {
                    state.release_repository = Some(repo);
                    state.release_tag = state
                        .release_report
                        .as_ref()
                        .map(|r| r.tag_name.clone())
                        .unwrap_or_default();
                    state.release_draft = true;
                    state.release_prerelease = false;
                }
            });
        },
    );
    if live_release_target.is_none() {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Select a live GitHub repository in the header scope to generate or publish release reports. Workspace-wide brief and recent events remain available.",
                )
                .size(tokens.micro())
                .color(tokens.warning),
            );
        });
        ui.add_space(6.0 * tokens.scale);
    }
    components::section_header(
        ui,
        tokens,
        "Project brief · workspace-wide",
        Some("Facts, derived metrics and inferences remain separate"),
    );
    if let Some(brief) = &state.brief {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal(|ui| {
                components::badge(ui, tokens, &brief.range, tokens.info);
                components::badge(
                    ui,
                    tokens,
                    &format!(
                        "freshness: {}",
                        brief
                            .freshness
                            .map(components::short_time)
                            .unwrap_or_else(|| "unavailable".into())
                    ),
                    tokens.text_muted,
                );
            });
            for (label, statements) in [
                ("Observed facts", &brief.facts),
                ("Derived metrics", &brief.metrics),
                ("AI inference", &brief.inferences),
                ("Recommendations", &brief.next_steps),
            ] {
                if statements.is_empty() {
                    continue;
                }
                ui.label(
                    RichText::new(label)
                        .size(9.5)
                        .strong()
                        .color(tokens.text_faint),
                );
                for item in statements.iter().take(8) {
                    ui.horizontal_wrapped(|ui| {
                        components::evidence_chip(ui, tokens, item.kind, None);
                        ui.label(
                            RichText::new(&item.text)
                                .size(10.5)
                                .color(tokens.text_muted),
                        );
                        for evidence in item.evidence.iter().take(2) {
                            if let Some(url) = &evidence.url
                                && ui.small_button(&evidence.label).clicked()
                            {
                                let _ = webbrowser::open(url);
                            }
                        }
                    });
                }
            }
            if !brief.missing.is_empty() {
                ui.label(
                    RichText::new(format!("Missing data: {}", brief.missing.join(" · ")))
                        .size(10.0)
                        .color(tokens.warning),
                );
            }
        });
        ui.add_space(8.0);
    } else {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(
                    "No workspace brief generated yet. Generation is a deliberate action and runs locally unless external AI is explicitly enabled.",
                )
                .size(tokens.micro())
                .color(tokens.text_muted),
            );
        });
        ui.add_space(6.0 * tokens.scale);
    }
    components::section_header(
        ui,
        tokens,
        "Releases",
        Some("Reports are evidence-backed; publication is separate and guarded"),
    );
    if let Some(repo_id) = state.release_repository.clone()
        && release_target_repo(state).as_deref() == Some(repo_id.as_str())
    {
        let mut tag = state.release_tag.clone();
        let mut name = state.release_name.clone();
        let mut body = state
            .release_report
            .as_ref()
            .map(|r| r.draft_notes.clone())
            .unwrap_or_default();
        let mut draft = state.release_draft;
        let mut prerelease = state.release_prerelease;
        let mut confirm = false;
        let mut close = false;
        components::centered_modal(ui.ctx(), tokens, 620.0, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Publish GitHub release")
                        .size(17.0)
                        .strong()
                        .color(tokens.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new(
                    "This is an external mutation. Draft mode creates an unpublished release; publishing requires Modify GitHub permission and confirmation.",
                )
                .size(10.5)
                .color(tokens.warning),
            );
            ui.horizontal(|ui| {
                ui.label("Tag");
                ui.add(egui::TextEdit::singleline(&mut tag).desired_width(180.0));
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(260.0));
            });
            ui.checkbox(&mut draft, "Create as draft");
            ui.checkbox(&mut prerelease, "Mark as prerelease");
            ui.add(
                egui::TextEdit::multiline(&mut body)
                    .desired_rows(10)
                    .desired_width(f32::INFINITY)
                    .hint_text("Release notes"),
            );
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if ui
                    .add(egui::Button::new("Create release").fill(tokens.accent))
                    .clicked()
                {
                    confirm = true;
                }
                ui.label(
                    RichText::new(format!(
                        "Repository: {} · Modify GitHub: {}",
                        state
                            .bootstrap
                            .repositories
                            .iter()
                            .find(|r| r.id == repo_id)
                            .map(|r| r.full_name.as_str())
                            .unwrap_or("—"),
                        state.bootstrap.permissions.modify_github
                    ))
                    .size(9.5)
                    .color(tokens.text_faint),
                );
            });
        });
        if close {
            state.release_repository = None;
        }
        if confirm {
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service
                    .publish_release(&repo_id, &tag, &name, &body, draft, prerelease, true)
                    .await
                {
                    Ok(url) => {
                        let _ = tx.send(UiEvent::Toast(format!("Release created: {url}")));
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
            state.release_repository = None;
        }
    }
    if let Some(report) = &state.release_report {
        components::panel(tokens).show(ui, |ui| {
            ui.label(
                RichText::new("Release readiness")
                    .size(14.0)
                    .strong()
                    .color(tokens.text),
            );
            ui.label(
                RichText::new(format!(
                    "{} · {} merged PRs · generated {}",
                    report.tag_name,
                    report.merged_prs.len(),
                    report.generated_at.format("%Y-%m-%d %H:%M")
                ))
                .size(10.0)
                .color(tokens.text_faint),
            );
            for item in &report.readiness {
                ui.horizontal_wrapped(|ui| {
                    components::evidence_chip(ui, tokens, item.kind, None);
                    ui.label(
                        RichText::new(&item.text)
                            .size(10.5)
                            .color(tokens.text_muted),
                    );
                });
            }
            if !report.blockers.is_empty() {
                ui.label(
                    RichText::new("BLOCKERS")
                        .size(9.0)
                        .strong()
                        .color(tokens.danger),
                );
                for item in &report.blockers {
                    ui.label(
                        RichText::new(format!("· {}", item.text))
                            .size(10.0)
                            .color(tokens.warning),
                    );
                }
            }
            if !report.breaking_changes.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "{} potential breaking change(s)",
                        report.breaking_changes.len()
                    ))
                    .size(10.0)
                    .color(tokens.warning),
                );
            }
            if !report.migration_changes.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "{} migration/schema change(s) detected",
                        report.migration_changes.len()
                    ))
                    .size(10.0)
                    .color(tokens.warning),
                );
            }
            if !report.dependency_changes.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "{} dependency-lock change(s) detected",
                        report.dependency_changes.len()
                    ))
                    .size(10.0)
                    .color(tokens.info),
                );
            }
            if !report.draft_notes.is_empty() {
                ui.collapsing("Draft release notes (review before use)", |ui| {
                    ui.label(
                        RichText::new(&report.draft_notes)
                            .monospace()
                            .size(9.5)
                            .color(tokens.text_muted),
                    );
                });
            }
        });
        ui.add_space(8.0);
    }
    components::section_header(
        ui,
        tokens,
        "Recent events",
        Some("Workspace-wide cached updates across repositories"),
    );
    for item in &state.bootstrap.dashboard.activity {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal(|ui| {
                components::badge(ui, tokens, &item.kind, tokens.info);
                ui.label(
                    RichText::new(&item.title)
                        .size(12.0)
                        .strong()
                        .color(tokens.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(components::short_time(item.occurred_at))
                            .size(10.0)
                            .color(tokens.text_faint),
                    );
                });
            });
            ui.label(
                RichText::new(format!("{} · {}", item.repository, item.actor))
                    .size(10.5)
                    .color(tokens.text_muted),
            );
        });
        ui.add_space(4.0);
    }
    components::section_header(ui, tokens, "Recent releases", None);
    for release in &state.bootstrap.dashboard.recent_releases {
        components::inset(tokens).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&release.tag_name)
                        .monospace()
                        .size(11.0_f32)
                        .color(tokens.info),
                );
                ui.label(
                    RichText::new(&release.name)
                        .size(12.0)
                        .strong()
                        .color(tokens.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Open").clicked() {
                        let _ = webbrowser::open(&release.html_url);
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
}

/// Release actions require an explicitly selected live GitHub repository; a
/// workspace-wide scope or demo repository cannot publish or report releases.
pub fn release_target_repo(state: &UiState) -> Option<String> {
    let scope = state.repository_scope.as_ref()?;
    state
        .bootstrap
        .repositories
        .iter()
        .find(|repo| &repo.id == scope && repo.origin == DataOrigin::GitHub)
        .map(|repo| repo.id.clone())
}

pub fn activity_scope_label(state: &UiState) -> String {
    if let Some(repo) = state.repository_scope.as_ref().and_then(|id| {
        state
            .bootstrap
            .repositories
            .iter()
            .find(|repo| &repo.id == id)
    }) {
        format!("Scoped · {} · brief is workspace-wide", repo.full_name)
    } else {
        "Workspace-wide · all repositories".into()
    }
}

/// Invalidate a release draft when the selected scope changes away from its
/// destination so the modal can never silently target another repository.
pub fn invalidate_stale_release_draft(state: &mut UiState) {
    if let Some(repo_id) = state.release_repository.clone()
        && release_target_repo(state).as_deref() != Some(repo_id.as_str())
    {
        state.release_repository = None;
    }
}

#[cfg(test)]
mod secondary_ui_tests {
    use super::*;
    use crate::state::UiState;
    use gitpilot_core::{AppSettings, Bootstrap};

    fn state_with_repos() -> UiState {
        let mut bootstrap = Bootstrap {
            settings: AppSettings::default(),
            permissions: Default::default(),
            accounts: vec![],
            repositories: vec![
                crate::screens::issues::test_repo("live-1", "acme/live", DataOrigin::GitHub),
                crate::screens::issues::test_repo("demo-1", "acme/demo", DataOrigin::Demo),
            ],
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
    fn secondary_ui_draft_release_changing_scope_is_invalidated() {
        let mut state = state_with_repos();
        assert!(release_target_repo(&state).is_none());
        state.repository_scope = Some("live-1".into());
        assert_eq!(release_target_repo(&state).as_deref(), Some("live-1"));
        state.release_repository = Some("live-1".into());
        state.release_tag = "v1.0.0".into();
        // Changing scope to the demo repository invalidates the draft.
        state.repository_scope = Some("demo-1".into());
        assert!(release_target_repo(&state).is_none());
        invalidate_stale_release_draft(&mut state);
        assert!(state.release_repository.is_none());
        // Changing to another live repository also invalidates the old draft.
        state.repository_scope = Some("live-1".into());
        state.release_repository = Some("live-1".into());
        state.repository_scope = None;
        invalidate_stale_release_draft(&mut state);
        assert!(state.release_repository.is_none());
        assert!(activity_scope_label(&state).contains("Workspace-wide"));
    }
}
