//! Settings with a scrollable category list and one form pane. Each form edits
//! a local draft with explicit Save and Discard; permission impact is shown
//! before saving and optional provider/review/sandbox controls stay separate.

use crate::components;
use crate::state::{SettingsTab, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, PermissionPolicy, ThemeMode};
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
    components::page_header(
        ui,
        tokens,
        "Settings",
        "Categorized preferences with explicit drafts, save and discard",
        |_ui| {},
    );
    if state.settings_draft_tab != Some(state.settings_tab)
        || state.settings_draft.is_none()
        || state.permission_draft.is_none()
    {
        state.settings_draft_tab = Some(state.settings_tab);
        state.settings_draft = Some(state.bootstrap.settings.clone());
        state.permission_draft = Some(state.bootstrap.permissions.clone());
    }
    let tabs = [
        (SettingsTab::Appearance, "Appearance"),
        (SettingsTab::GitHub, "GitHub"),
        (SettingsTab::Providers, "Providers"),
        (SettingsTab::Routing, "Routing"),
        (SettingsTab::Review, "Review"),
        (SettingsTab::Privacy, "Privacy & permissions"),
        (SettingsTab::Notifications, "Notifications"),
        (SettingsTab::Sandbox, "Sandbox"),
        (SettingsTab::Data, "Data"),
    ];
    ui.horizontal_top(|ui| {
        let list_width = (190.0 * tokens.scale).min(ui.available_width() * 0.28);
        ui.allocate_ui_with_layout(
            egui::vec2(list_width, ui.available_height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("settings_categories")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (tab, label) in tabs {
                            let selected = state.settings_tab == tab;
                            let response = ui.add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .size(tokens.font_small().size)
                                        .color(if selected {
                                            tokens.text
                                        } else {
                                            tokens.text_muted
                                        }),
                                )
                                .fill(if selected {
                                    tokens.selection
                                } else {
                                    tokens.sidebar
                                })
                                .stroke(if selected {
                                    egui::Stroke::new(1.5_f32, tokens.accent)
                                } else {
                                    egui::Stroke::new(1.0_f32, tokens.border)
                                })
                                .min_size(egui::vec2(ui.available_width(), tokens.hit_height())),
                            );
                            if response.clicked() {
                                state.settings_tab = tab;
                                state.settings_draft = Some(state.bootstrap.settings.clone());
                                state.permission_draft = Some(state.bootstrap.permissions.clone());
                                state.settings_draft_tab = Some(tab);
                            }
                        }
                        components::divider(ui, tokens);
                        ui.label(
                            RichText::new("Shortcuts")
                                .size(tokens.micro())
                                .color(tokens.text_faint),
                        );
                        if components::button(ui, tokens, "Setup").clicked() {
                            state.screen = crate::nav::Screen::Onboarding;
                        }
                        if components::button(ui, tokens, "Application health").clicked() {
                            state.screen = crate::nav::Screen::Health;
                        }
                        ui.label(
                            RichText::new(
                                "Optional providers, review policy, sandbox and alerts are configured here, not in Setup.",
                            )
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                        );
                    });
            },
        );
        ui.add_space(12.0 * tokens.scale);
        ui.separator();
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.available_height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("settings_form_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let title = tabs
                            .iter()
                            .find(|(tab, _)| *tab == state.settings_tab)
                            .map(|(_, label)| *label)
                            .unwrap_or("Settings");
                        ui.label(
                            RichText::new(title)
                                .size(tokens.detail())
                                .strong()
                                .color(tokens.text),
                        );
                        ui.add_space(4.0 * tokens.scale);
                        let settings_dirty = state
                            .settings_draft
                            .as_ref()
                            .is_some_and(|draft| draft != &state.bootstrap.settings);
                        let permissions_dirty = state
                            .permission_draft
                            .as_ref()
                            .is_some_and(|draft| draft != &state.bootstrap.permissions);
                        match state.settings_tab {
                            SettingsTab::Appearance => appearance(ui, state, tokens),
                            SettingsTab::GitHub => github(ui, state, tokens),
                            SettingsTab::Providers => providers(ui, state, tokens),
                            SettingsTab::Routing => routing(ui, state, tokens, service, runtime, tx),
                            SettingsTab::Review => review(ui, state, tokens, service, runtime, tx),
                            SettingsTab::Privacy => privacy(ui, state, tokens, service, runtime, tx),
                            SettingsTab::Notifications => notifications(
                                ui, state, tokens, service, runtime, tx,
                            ),
                            SettingsTab::Sandbox => sandbox(ui, state, tokens),
                            SettingsTab::Data => data(ui, state, tokens, service, runtime, tx),
                        }
                        if matches!(
                            state.settings_tab,
                            SettingsTab::Appearance
                                | SettingsTab::Notifications
                                | SettingsTab::Sandbox
                                | SettingsTab::Data
                                | SettingsTab::Privacy
                        ) {
                            components::divider(ui, tokens);
                            if state.settings_tab == SettingsTab::Privacy {
                                permission_impact(ui, state, tokens);
                            }
                            ui.horizontal_wrapped(|ui| {
                                let dirty = settings_dirty || permissions_dirty;
                                ui.add_enabled_ui(dirty, |ui| {
                                    if components::primary_button(ui, tokens, "Save").clicked() {
                                        save_drafts(state, service, runtime, tx);
                                    }
                                });
                                ui.add_enabled_ui(dirty, |ui| {
                                    if components::button(ui, tokens, "Discard").clicked() {
                                        state.settings_draft =
                                            Some(state.bootstrap.settings.clone());
                                        state.permission_draft =
                                            Some(state.bootstrap.permissions.clone());
                                    }
                                });
                                if dirty {
                                    components::badge(ui, tokens, "Unsaved changes", tokens.warning);
                                } else {
                                    ui.label(
                                        RichText::new("No unsaved changes")
                                            .size(tokens.micro())
                                            .color(tokens.text_faint),
                                    );
                                }
                            });
                        } else if state.settings_tab == SettingsTab::Review {
                            ui.horizontal(|ui| {
                                if components::button(ui, tokens, "Discard review changes").clicked() {
                                    state.review_policy_draft =
                                        state.bootstrap.review_policy.clone();
                                }
                            });
                        } else if state.settings_tab == SettingsTab::Routing {
                            ui.horizontal(|ui| {
                                if components::button(ui, tokens, "Discard routing drafts").clicked() {
                                    state.routing_drafts = state.bootstrap.routing.clone();
                                    state.saved_pr_views.clear();
                                }
                            });
                        }
                    });
            },
        );
    });
}

fn save_drafts(
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let settings = state
        .settings_draft
        .clone()
        .unwrap_or_else(|| state.bootstrap.settings.clone());
    let permissions = state
        .permission_draft
        .clone()
        .unwrap_or_else(|| state.bootstrap.permissions.clone());
    let settings_changed = settings != state.bootstrap.settings;
    let permissions_changed = permissions != state.bootstrap.permissions;
    state.bootstrap.settings = settings.clone();
    state.bootstrap.permissions = permissions.clone();
    let service = Arc::clone(service);
    let tx = tx.clone();
    let allowed_executables = settings.allowed_executables.clone();
    let sandbox_backend = settings.sandbox_backend.clone();
    runtime.spawn(async move {
        if settings_changed && let Err(error) = service.save_settings(&settings).await {
            let _ = tx.send(UiEvent::Error(format!(
                "Settings save failed: {}",
                error.user_message()
            )));
            return;
        }
        if permissions_changed && let Err(error) = service.save_permissions(&permissions).await {
            let _ = tx.send(UiEvent::Error(format!(
                "Permission save failed: {}",
                error.user_message()
            )));
            return;
        }
        let _ = (allowed_executables, sandbox_backend);
        let _ = tx.send(UiEvent::Toast("Settings saved.".into()));
        let _ = tx.send(UiEvent::BootstrapRefreshed);
    });
}

fn permission_impact(ui: &mut egui::Ui, state: &UiState, tokens: &Tokens) {
    let Some(draft) = &state.permission_draft else {
        return;
    };
    let current = &state.bootstrap.permissions;
    let checks: [(&str, bool, bool); 10] = [
        ("Read GitHub data", draft.read_github, current.read_github),
        (
            "Index repository content locally",
            draft.index_repository,
            current.index_repository,
        ),
        (
            "Send selected context to external AI providers",
            draft.external_ai,
            current.external_ai,
        ),
        (
            "Execute allow-listed local tools",
            draft.local_execution,
            current.local_execution,
        ),
        (
            "Modify local files",
            draft.modify_local_files,
            current.modify_local_files,
        ),
        (
            "Modify GitHub resources",
            draft.modify_github,
            current.modify_github,
        ),
        (
            "Publish review comments",
            draft.publish_reviews,
            current.publish_reviews,
        ),
        (
            "Approve or merge pull requests",
            draft.approve_or_merge,
            current.approve_or_merge,
        ),
        (
            "Run scheduled automations",
            draft.scheduled_automations,
            current.scheduled_automations,
        ),
        (
            "Strict local-only mode (overrides external AI)",
            draft.local_only,
            current.local_only,
        ),
    ];
    let granted: Vec<&str> = checks
        .iter()
        .filter(|(_, now, before)| *now && !*before)
        .map(|(label, _, _)| *label)
        .collect();
    let revoked: Vec<&str> = checks
        .iter()
        .filter(|(_, now, before)| !*now && *before)
        .map(|(label, _, _)| *label)
        .collect();
    let mut messages = Vec::new();
    if !granted.is_empty() {
        messages.push(format!("Saving will grant: {}", granted.join("; ")));
    }
    if !revoked.is_empty() {
        messages.push(format!("Saving will revoke: {}", revoked.join("; ")));
    }
    if messages.is_empty() {
        return;
    }
    components::inset(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Permission impact before saving")
                .size(tokens.micro())
                .strong()
                .color(tokens.warning),
        );
        for message in messages {
            ui.label(
                RichText::new(message)
                    .size(tokens.micro())
                    .color(tokens.warning),
            );
        }
        ui.label(
            RichText::new(
                "Permissions are enforced at the service boundary. Writes, publication and execution stay denied unless explicitly granted.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
    ui.add_space(4.0 * tokens.scale);
}

fn appearance(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens) {
    let Some(draft) = state.settings_draft.as_mut() else {
        return;
    };
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Theme")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut draft.theme, ThemeMode::Dark, "Dark");
            ui.selectable_value(&mut draft.theme, ThemeMode::Light, "Light");
            ui.selectable_value(
                &mut draft.theme,
                ThemeMode::System,
                "System (explicit dark fallback)",
            );
        });
        ui.label(
            RichText::new(
                "System follows the OS when available; this build falls back to dark explicitly.",
            )
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
        ui.add_space(6.0 * tokens.scale);
        ui.label(
            RichText::new("Density")
                .size(tokens.micro())
                .color(tokens.text_faint),
        );
        ui.horizontal(|ui| {
            ui.selectable_value(&mut draft.density, "comfortable".into(), "Comfortable");
            ui.selectable_value(&mut draft.density, "compact".into(), "Compact");
        });
        ui.label(
            RichText::new("Font scale")
                .size(tokens.micro())
                .color(tokens.text_faint),
        );
        ui.add(egui::Slider::new(&mut draft.font_scale, 0.8..=1.4).step_by(0.05));
    });
    components::panel(tokens).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Keyboard reference")
                    .size(tokens.small())
                    .strong()
                    .color(tokens.text),
            );
            if components::button(ui, tokens, "Open").clicked() {
                state.show_shortcuts = true;
            }
        });
    });
}

fn github(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens) {
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Connected accounts")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        if state.bootstrap.accounts.is_empty() {
            ui.label(
                RichText::new("No GitHub account connected. Demo data remains visible.")
                    .size(tokens.meta())
                    .color(tokens.text_muted),
            );
        }
        for account in &state.bootstrap.accounts {
            ui.horizontal_wrapped(|ui| {
                components::status_dot(ui, tokens.success);
                ui.label(
                    RichText::new(format!("{} · {}", account.login, account.host))
                        .size(tokens.small())
                        .color(tokens.text),
                );
                if let Some(at) = account.last_validated_at {
                    ui.label(
                        RichText::new(format!("verified {}", components::short_time(at)))
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                    );
                }
            });
        }
        if components::button(ui, tokens, "Connect account").clicked() {
            state.github_token.clear();
            state.palette_hint = "connect_github".into();
        }
        ui.label(
            RichText::new(
                "Use device authorization or a fine-grained PAT. Required scopes cover Metadata, Contents, Issues, Pull requests and Checks (read). Tokens live in the OS keychain and are never stored in SQLite or logs.",
            )
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
    });
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Enterprise endpoint")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.github_host)
                .desired_width(f32::INFINITY)
                .hint_text("github.example.com"),
        );
        ui.label(
            RichText::new(
                "GitHub Enterprise Server uses https://HOST/api/v3 and GitHub.com uses https://api.github.com. Plain HTTP is rejected.",
            )
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
    });
}

fn providers(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens) {
    for provider in state.bootstrap.providers.clone() {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                components::status_dot(
                    ui,
                    if provider.has_credential {
                        tokens.success
                    } else {
                        tokens.text_faint
                    },
                );
                ui.label(
                    RichText::new(&provider.display_name)
                        .size(tokens.small())
                        .strong()
                        .color(tokens.text),
                );
                components::badge(ui, tokens, &provider.kind, tokens.info);
                if provider.local_only {
                    components::badge(ui, tokens, "local only", tokens.success);
                }
                if components::button(ui, tokens, "Configure").clicked() {
                    state.selected_provider = Some(provider.id.clone());
                    state.palette_hint = "provider_setup".into();
                }
            });
            ui.label(
                RichText::new(format!(
                    "{} · {} · context {}",
                    provider.model,
                    if provider.has_credential {
                        "credential ready"
                    } else {
                        "no credential"
                    },
                    provider.context_limit
                ))
                .size(tokens.micro())
                .color(tokens.text_muted),
            );
        });
        ui.add_space(4.0 * tokens.scale);
    }
    components::inset(tokens).show(ui, |ui| {
        ui.label(
            RichText::new(
                "Providers use separate documented protocols: OpenAI Responses, Anthropic Messages, Gemini generateContent, OpenAI-compatible chat completions, and Ollama chat. API keys are stored with the OS credential adapter. Configuring a provider does not grant external-AI permission.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
}

fn routing(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Task routing")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.label(
            RichText::new(
                "Default routing uses the deterministic local mock until you explicitly configure a real provider. Fallbacks are disclosed in usage records; a weaker model is never selected silently.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
    let mut save_routing = None;
    for policy in &mut state.routing_drafts {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&policy.task)
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.text),
                );
                egui::ComboBox::from_id_salt(format!("routing_{}", policy.task))
                    .selected_text(
                        state
                            .bootstrap
                            .providers
                            .iter()
                            .find(|p| p.id == policy.primary_provider_id)
                            .map(|p| p.display_name.as_str())
                            .unwrap_or("missing provider"),
                    )
                    .show_ui(ui, |ui| {
                        for provider in &state.bootstrap.providers {
                            if ui
                                .selectable_label(
                                    policy.primary_provider_id == provider.id,
                                    &provider.display_name,
                                )
                                .clicked()
                            {
                                policy.primary_provider_id = provider.id.clone();
                            }
                        }
                    });
                ui.label("budget $");
                ui.add(
                    egui::DragValue::new(&mut policy.max_cost_usd)
                        .range(0.0..=20.0)
                        .speed(0.01),
                );
                if components::button(ui, tokens, "Save").clicked() {
                    save_routing = Some(policy.clone());
                }
            });
        });
    }
    if let Some(policy) = save_routing {
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            match service.save_routing(&policy).await {
                Ok(()) => {
                    let _ = tx.send(UiEvent::Toast("Routing policy saved.".into()));
                    let _ = tx.send(UiEvent::BootstrapRefreshed);
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }
    components::panel(tokens).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Usage")
                    .size(tokens.small())
                    .strong()
                    .color(tokens.text),
            );
            if components::button(ui, tokens, "Refresh").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    if let Ok(usage) = service.store.usage_summary().await {
                        let _ = tx.send(UiEvent::Usage(usage));
                    }
                });
            }
        });
        components::kv(
            ui,
            tokens,
            "Requests",
            &state.bootstrap.usage.requests.to_string(),
        );
        components::kv(
            ui,
            tokens,
            "Tokens",
            &state.bootstrap.usage.tokens.to_string(),
        );
        components::kv(
            ui,
            tokens,
            "Estimated cost (labeled estimate)",
            &format!("${:.4}", state.bootstrap.usage.estimated_cost_usd),
        );
    });
}

fn review(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let policy = &mut state.review_policy_draft;
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Review pipeline")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.checkbox(&mut policy.enabled, "Enable review runs");
        ui.checkbox(&mut policy.auto_review_on_open, "On PR opened");
        ui.checkbox(&mut policy.review_on_new_commits, "On new commits");
        ui.checkbox(&mut policy.include_drafts, "Include drafts");
        ui.horizontal(|ui| {
            ui.label("Depth");
            egui::ComboBox::from_id_salt("review_depth_settings")
                .selected_text(format!("{:?}", policy.depth))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut policy.depth,
                        gitpilot_core::ReviewDepth::Fast,
                        "Fast",
                    );
                    ui.selectable_value(
                        &mut policy.depth,
                        gitpilot_core::ReviewDepth::Balanced,
                        "Balanced",
                    );
                    ui.selectable_value(
                        &mut policy.depth,
                        gitpilot_core::ReviewDepth::Deep,
                        "Deep",
                    );
                });
        });
        ui.horizontal(|ui| {
            ui.label("Budget $");
            ui.add(
                egui::DragValue::new(&mut policy.budget_usd)
                    .range(0.0..=10.0)
                    .speed(0.05),
            );
            ui.label("Concurrency");
            ui.add(egui::DragValue::new(&mut policy.concurrency).range(1..=8));
        });
        ui.label(
            RichText::new(
                "Automatic reviews remain private. Publication requires separate permission and explicit confirmation from the review detail screen.",
            )
            .size(tokens.micro())
            .color(tokens.warning),
        );
        if components::primary_button(ui, tokens, "Save review policy").clicked() {
            let policy = policy.clone();
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service.save_review_policy(&policy).await {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast("Review policy saved.".into()));
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
    });
}

fn privacy(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let Some(permissions) = state.permission_draft.as_mut() else {
        return;
    };
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Permission domains")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.label(
            RichText::new(
                "Enforced at the service boundary. Writes and execution are denied by default; saving shows the impact first.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
        ui.add_space(4.0 * tokens.scale);
        ui.checkbox(&mut permissions.read_github, "Read GitHub data");
        ui.checkbox(
            &mut permissions.index_repository,
            "Index repository content locally",
        );
        ui.checkbox(
            &mut permissions.external_ai,
            "Send selected context to external AI providers",
        );
        ui.checkbox(
            &mut permissions.local_execution,
            "Execute allow-listed local tools",
        );
        ui.checkbox(&mut permissions.modify_local_files, "Modify local files");
        ui.checkbox(&mut permissions.modify_github, "Modify GitHub resources");
        ui.checkbox(&mut permissions.publish_reviews, "Publish review comments");
        ui.checkbox(
            &mut permissions.approve_or_merge,
            "Approve or merge pull requests",
        );
        ui.checkbox(
            &mut permissions.scheduled_automations,
            "Run scheduled automations",
        );
        ui.checkbox(
            &mut permissions.local_only,
            "Strict local-only mode (overrides external AI)",
        );
    });
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Permission audit")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        for permission in gitpilot_core::permissions::ALL_PERMISSIONS {
            let allowed = permission_allowed(&state.bootstrap.permissions, permission);
            components::kv(
                ui,
                tokens,
                permission.label(),
                if allowed { "allowed" } else { "denied" },
            );
        }
        ui.label(
            RichText::new(format!(
                "Current local-only mode: {}",
                if state.bootstrap.permissions.local_only {
                    "enforced"
                } else {
                    "off"
                }
            ))
            .size(tokens.micro())
            .color(if state.bootstrap.permissions.local_only {
                tokens.success
            } else {
                tokens.warning
            }),
        );
    });
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Audit trail")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        if state.audit.is_empty() {
            ui.label(
                RichText::new("No audit events loaded.")
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
            if components::button(ui, tokens, "Load audit trail").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    match service.audit_events().await {
                        Ok(events) => {
                            let _ = tx.send(UiEvent::Audit(events));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
        } else if components::button(ui, tokens, "Export audit metadata").clicked() {
            let rows = state
                .audit
                .iter()
                .map(|event| {
                    format!(
                        "{}\t{}\t{}\t{}\t{}",
                        event.occurred_at.to_rfc3339(),
                        event.actor,
                        event.action,
                        event.outcome,
                        event.target
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let path = std::path::Path::new(&state.bootstrap.data_dir).join(format!(
                "audit-export-{}.tsv",
                chrono::Utc::now().format("%Y%m%d-%H%M%S")
            ));
            match std::fs::write(&path, rows) {
                Ok(()) => state.error = Some(format!("Audit exported to {}", path.display())),
                Err(error) => state.error = Some(format!("Audit export failed: {error}")),
            }
        }
        for event in state.audit.iter().take(20) {
            ui.horizontal_wrapped(|ui| {
                components::badge(
                    ui,
                    tokens,
                    &event.outcome,
                    if event.outcome == "success" {
                        tokens.success
                    } else {
                        tokens.warning
                    },
                );
                ui.label(
                    RichText::new(&event.action)
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.text),
                );
                ui.label(
                    RichText::new(&event.target)
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                );
            });
        }
    });
}

fn notifications(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let Some(draft) = state.settings_draft.as_mut() else {
        return;
    };
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Notification policy")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.checkbox(
            &mut draft.notifications_enabled,
            "In-app notifications enabled",
        );
        ui.checkbox(
            &mut draft.native_notifications_enabled,
            "Deliver new alerts through the operating system",
        );
        ui.label(
            RichText::new(format!(
                "Native notification adapter: {}",
                state.native_notification_status
            ))
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
        ui.checkbox(
            &mut draft.demo_enabled,
            "Demo profile available on first launch",
        );
        ui.label(
            RichText::new(
                "Contributor views are team-level by default. Optional activity counters are context, never performance scores or rankings.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
        ui.checkbox(
            &mut draft.individual_analytics_enabled,
            "Show contributor activity counters (not a performance score)",
        );
        let live_repos: Vec<_> = state
            .bootstrap
            .repositories
            .iter()
            .filter(|repo| repo.origin == gitpilot_core::DataOrigin::GitHub)
            .cloned()
            .collect();
        for repo in live_repos {
            let enabled = draft
                .per_repository_notifications
                .entry(repo.id.clone())
                .or_insert(true);
            ui.checkbox(enabled, format!("Notify for {}", repo.full_name));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Quiet hours");
            let mut value = draft.quiet_hours.clone().unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut value)
                        .hint_text("22:00-07:00")
                        .desired_width(130.0 * tokens.scale),
                )
                .changed()
            {
                draft.quiet_hours = (!value.trim().is_empty()).then(|| value.trim().into());
            }
        });
        ui.horizontal(|ui| {
            ui.label("Sync interval");
            ui.add(
                egui::DragValue::new(&mut draft.sync_interval_minutes)
                    .range(1..=1440)
                    .suffix(" min"),
            );
        });
        ui.checkbox(
            &mut draft.embeddings_enabled,
            "Enable optional embedding ranking",
        );
        ui.checkbox(
            &mut draft.external_embeddings_approved,
            "Approve sending indexed text to a configured external embedding provider",
        );
        ui.label(
            RichText::new(format!("Knowledge index: {}", state.embedding_status))
                .size(tokens.micro())
                .color(tokens.text_faint),
        );
        ui.label(
            RichText::new(
                "Alerts are deduplicated by stable event key. Periodic sync uses this interval for connected live accounts. Native delivery is best-effort and requires OS permission; quiet hours suppress alert creation and delivery.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
        if components::button(ui, tokens, "Send test notification").clicked() {
            let service = Arc::clone(service);
            let tx = tx.clone();
            runtime.spawn(async move {
                match service.test_native_notification().await {
                    Ok(()) => {
                        let _ = tx.send(UiEvent::Toast(
                            "Native test notification submitted.".into(),
                        ));
                    }
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
    });
}

fn sandbox(ui: &mut egui::Ui, state: &mut UiState, tokens: &Tokens) {
    let Some(draft) = state.settings_draft.as_mut() else {
        return;
    };
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Local execution policy")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        components::kv(
            ui,
            tokens,
            "Local execution",
            if state.bootstrap.permissions.local_execution {
                "enabled"
            } else {
                "denied by default"
            },
        );
        components::kv(
            ui,
            tokens,
            "File modifications",
            if state.bootstrap.permissions.modify_local_files {
                "enabled"
            } else {
                "denied"
            },
        );
        components::kv(ui, tokens, "Network for commands", "denied by default");
        ui.horizontal_wrapped(|ui| {
            ui.label("Backend");
            egui::ComboBox::from_id_salt("sandbox_backend")
                .selected_text(&draft.sandbox_backend)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut draft.sandbox_backend,
                        "host".into(),
                        "Host process guard",
                    );
                    ui.selectable_value(
                        &mut draft.sandbox_backend,
                        "docker".into(),
                        "Docker container",
                    );
                    ui.selectable_value(
                        &mut draft.sandbox_backend,
                        "podman".into(),
                        "Podman container",
                    );
                });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Container image");
            ui.add(
                egui::TextEdit::singleline(&mut draft.sandbox_image)
                    .hint_text("rust:1.88-bookworm")
                    .desired_width(240.0 * tokens.scale),
            );
        });
        ui.checkbox(
            &mut draft.sandbox_allow_network,
            "Allow network for explicitly network-enabled commands",
        );
        ui.checkbox(
            &mut draft.sandbox_allow_file_writes,
            "Allow workspace writes for explicitly modifying commands",
        );
        let allowed = draft.allowed_executables.join(", ");
        ui.label(
            RichText::new(format!(
                "Allow-listed executables: {}",
                if allowed.trim().is_empty() {
                    "(none)"
                } else {
                    &allowed
                }
            ))
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
        let mut executables = allowed;
        if ui
            .add(
                egui::TextEdit::singleline(&mut executables)
                    .hint_text("comma separated allow-list")
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            draft.allowed_executables = executables
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .collect();
        }
        ui.label(
            RichText::new(
                "Host mode uses a process guard, not a VM boundary. Container mode runs non-root with a read-only root filesystem, dropped capabilities, no host home mount and no Docker socket, PID/CPU/memory limits and network=none unless separately allowed. Docker must already be running.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
}

fn data(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Local storage")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        components::kv(ui, tokens, "Data directory", &state.bootstrap.data_dir);
        components::kv(
            ui,
            tokens,
            "Schema",
            "SQLite WAL · FTS5 · foreign keys · versioned migrations",
        );
        components::kv(
            ui,
            tokens,
            "Credential store",
            if state.bootstrap.credential_store_available {
                "OS keychain available"
            } else {
                "unsupported platform"
            },
        );
        ui.horizontal_wrapped(|ui| {
            if components::button(ui, tokens, "Backup now").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    match service.backup().await {
                        Ok(path) => {
                            let _ = tx.send(UiEvent::Toast(format!(
                                "Backup created at {}",
                                path.display()
                            )));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
            if components::button(ui, tokens, "Check integrity").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    match service.store.integrity_check().await {
                        Ok(result) => {
                            let _ = tx.send(UiEvent::Toast(format!("SQLite integrity: {result}")));
                        }
                        Err(error) => {
                            let _ = tx.send(UiEvent::Error(error.user_message()));
                        }
                    }
                });
            }
            if components::button(ui, tokens, "Delete local data").clicked() {
                state.confirmed_delete.clear();
                state.confirm_action = Some("delete_all".into());
            }
        });
        ui.label(
            RichText::new(
                "Deletion requires typing DELETE. Credentials remain in the OS keychain and must be disconnected separately; the database schema stays intact so the profile recovers cleanly on next launch.",
            )
            .size(tokens.micro())
            .color(tokens.text_faint),
        );
    });
    let Some(draft) = state.settings_draft.as_mut() else {
        return;
    };
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Retention")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.add(
            egui::DragValue::new(&mut draft.log_retention_days)
                .range(1..=365)
                .suffix(" days"),
        );
        ui.label(
            RichText::new(
                "Large Git histories and repository blobs are not stored in SQLite. Audit/provider usage retention is configurable.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
    components::panel(tokens).show(ui, |ui| {
        ui.label(
            RichText::new("Recovery")
                .size(tokens.small())
                .strong()
                .color(tokens.text),
        );
        ui.label(
            RichText::new(
                "Backups are SQLite files you can keep outside the app data directory. If configuration is corrupt, GitPilot falls back to safe defaults and this page stays accessible.",
            )
            .size(tokens.micro())
            .color(tokens.text_muted),
        );
    });
}

pub fn health(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    if !state.health_requested {
        state.health_requested = true;
        let service = Arc::clone(service);
        let tx = tx.clone();
        runtime.spawn(async move {
            match service.health().await {
                Ok(health) => {
                    let _ = tx.send(UiEvent::Health(health));
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }
    components::page_header(
        ui,
        tokens,
        "Application health",
        "Database integrity, credential adapter, source coverage and local runtime",
        |ui| {
            if components::button(ui, tokens, "Run checks").clicked() {
                let service = Arc::clone(service);
                let tx = tx.clone();
                runtime.spawn(async move {
                    if let Ok(health) = service.health().await {
                        let _ = tx.send(UiEvent::Health(health));
                    }
                });
            }
        },
    );
    egui::ScrollArea::vertical()
        .id_salt("health_scroll")
        .show(ui, |ui| {
            for (name, value) in &state.health {
                components::panel(tokens).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        components::status_dot(
                            ui,
                            if value.contains("error") || value.contains("unsupported") {
                                tokens.warning
                            } else {
                                tokens.success
                            },
                        );
                        ui.label(
                            RichText::new(name)
                                .size(tokens.small())
                                .strong()
                                .color(tokens.text),
                        );
                        ui.label(
                            RichText::new(value)
                                .size(tokens.micro())
                                .color(tokens.text_muted),
                        );
                    });
                });
                ui.add_space(4.0 * tokens.scale);
            }
            components::section_header(ui, tokens, "Runtime logs", None);
            ui.label(
                RichText::new(format!(
                    "Logs are written below {} with credential redaction. Set RUST_LOG for verbosity.",
                    state.bootstrap.data_dir
                ))
                .size(tokens.micro())
                .color(tokens.text_muted),
            );
            if components::button(ui, tokens, "Back to Settings").clicked() {
                state.screen = crate::nav::Screen::Settings;
            }
        });
}

fn permission_allowed(
    policy: &PermissionPolicy,
    permission: gitpilot_core::permissions::Permission,
) -> bool {
    use gitpilot_core::permissions::Permission;
    match permission {
        Permission::ReadGitHub => policy.read_github,
        Permission::IndexRepository => policy.index_repository,
        Permission::ExternalAi => policy.external_ai,
        Permission::LocalExecution => policy.local_execution,
        Permission::ModifyLocalFiles => policy.modify_local_files,
        Permission::ModifyGitHub => policy.modify_github,
        Permission::PublishReviews => policy.publish_reviews,
        Permission::ApproveOrMerge => policy.approve_or_merge,
        Permission::ScheduledAutomations => policy.scheduled_automations,
    }
}
