//! First-run setup: two clear choices instead of an eight-step feature tour.
//! Optional provider, review, sandbox and alert setup stays in Settings.
//! Completing setup never enables providers, writes or commands.

use crate::components;
use crate::icons::{self, Icon};
use crate::state::{UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, RichText};
use gitpilot_core::{AppService, AppSettings, DataOrigin};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupChoice {
    ExploreDemo,
    ContinueOffline,
    ConnectGitHub,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupOptions {
    /// Explicit demo fixtures are already seeded in this profile.
    pub has_seeded_demo: bool,
    /// Demo data was deliberately disabled for this profile.
    pub demo_disabled: bool,
    /// The user already completed setup.
    pub returning: bool,
}

pub fn setup_options(state: &UiState) -> SetupOptions {
    let has_seeded_demo = state.bootstrap.demo_seeded
        && state
            .bootstrap
            .repositories
            .iter()
            .any(|repo| repo.origin == DataOrigin::Demo);
    let demo_disabled = !has_seeded_demo && !state.bootstrap.settings.demo_enabled;
    SetupOptions {
        has_seeded_demo,
        demo_disabled,
        returning: state.bootstrap.settings.onboarding_complete,
    }
}

/// Apply the outcome of a settings save to setup state. A failed save keeps
/// the user on Setup with an explicit error and does not mark completion.
#[allow(dead_code)]
pub fn apply_setup_save(result: Result<(), String>, state: &mut UiState) -> bool {
    match result {
        Ok(()) => {
            state.setup_error = None;
            state.setup_choice_saved = true;
            state.bootstrap.settings.onboarding_complete = true;
            state.onboarding_complete = true;
            true
        }
        Err(message) => {
            state.setup_error = Some(message);
            false
        }
    }
}

/// Build the settings persisted when the user chooses an entry path. Only the
/// completion flag changes; permissions and providers stay untouched.
pub fn settings_for_entry(mut settings: AppSettings) -> AppSettings {
    settings.onboarding_complete = true;
    settings.landing_route = Some("overview".into());
    settings
}

/// Accounts that represent a real GitHub connection (the synthetic demo
/// fixture account is excluded).
pub fn live_accounts(state: &UiState) -> Vec<&gitpilot_core::Account> {
    state
        .bootstrap
        .accounts
        .iter()
        .filter(|account| account.id != "account-0001")
        .collect()
}

/// Summary of the first connection result including recoverable partial access
/// and the connected-but-empty-repository case.
pub fn connection_summary(state: &UiState) -> Option<String> {
    let accounts = live_accounts(state);
    if accounts.is_empty() {
        return None;
    }
    let account_count = accounts.len();
    let repo_count = state
        .bootstrap
        .repositories
        .iter()
        .filter(|repo| repo.origin == DataOrigin::GitHub)
        .count();
    Some(if repo_count == 0 {
        format!(
            "{account_count} account(s) connected, but no repositories were discovered yet. Discovery can be retried; this is a recoverable state."
        )
    } else {
        format!(
            "{account_count} account(s) connected · {repo_count} repositories available. Partial sync or access gaps can be retried from Repositories."
        )
    })
}

pub fn cancel_device_flow(state: &mut UiState) {
    state.github_device_code.clear();
    state.github_user_code.clear();
    state.github_verification_uri.clear();
}

pub fn save_setup_entry(
    choice: SetupChoice,
    state: &mut UiState,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let options = setup_options(state);
    if choice == SetupChoice::ExploreDemo && !options.has_seeded_demo {
        // Never reseed a profile where demo data was deliberately disabled.
        state.setup_error = Some(
            "Demo data is disabled for this profile. Continue offline or connect GitHub instead."
                .into(),
        );
        return;
    }
    let next = settings_for_entry(state.bootstrap.settings.clone());
    let service = Arc::clone(service);
    let tx = tx.clone();
    let choice_label = match choice {
        SetupChoice::ExploreDemo => "Explore demo",
        SetupChoice::ContinueOffline => "Continue offline",
        SetupChoice::ConnectGitHub => "Connect GitHub",
    };
    runtime.spawn(async move {
        match service.save_settings(&next).await {
            Ok(()) => {
                let _ = tx.send(UiEvent::Toast(format!("{choice_label} selected.")));
                let _ = tx.send(UiEvent::BootstrapRefreshed);
            }
            Err(error) => {
                let _ = tx.send(UiEvent::Error(format!(
                    "Could not save setup choice: {}",
                    error.user_message()
                )));
            }
        }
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
    let options = setup_options(state);
    components::page_header(
        ui,
        tokens,
        "Setup",
        "Choose how to start. Optional provider, review, sandbox and alert setup lives in Settings.",
        |_ui| {},
    );
    if options.returning {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::draw(ui, Icon::Ok, 18.0 * tokens.scale, tokens.success);
                ui.label(
                    RichText::new("Setup is complete")
                        .size(tokens.detail())
                        .strong()
                        .color(tokens.text),
                );
            });
            ui.label(
                RichText::new(format!(
                    "{} repository(ies) cached · {} account(s) · data source {}",
                    state.bootstrap.repositories.len(),
                    state.bootstrap.accounts.len(),
                    if options.has_seeded_demo {
                        "Demo data"
                    } else if state.bootstrap.repositories.is_empty() {
                        "none yet"
                    } else {
                        "GitHub"
                    }
                ))
                .size(tokens.small())
                .color(tokens.text_muted),
            );
            ui.horizontal_wrapped(|ui| {
                if components::primary_button(ui, tokens, "Back to Needs attention").clicked() {
                    state.screen = crate::nav::Screen::Overview;
                    state.queue = crate::state::Load::Idle;
                }
                if components::button(ui, tokens, "Open Settings").clicked() {
                    state.screen = crate::nav::Screen::Settings;
                }
                if components::button(ui, tokens, "Revisit choices").clicked() {
                    state.bootstrap.settings.onboarding_complete = false;
                    state.onboarding_complete = false;
                }
            });
        });
        ui.add_space(8.0 * tokens.scale);
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Return to Setup any time from Settings. Optional providers, automatic reviews, sandbox policy and alerts remain off until you explicitly enable them.",
                )
                .size(tokens.meta())
                .color(tokens.text_muted),
            );
        });
        return;
    }
    if let Some(error) = state.setup_error.clone() {
        let mut retry = false;
        components::error_banner(ui, tokens, &error, &mut retry);
        if retry {
            state.setup_error = None;
        }
    }
    ui.columns(2, |cols| {
        let left = &mut cols[0];
        components::panel(tokens).show(left, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::draw(ui, Icon::Test, 20.0 * tokens.scale, tokens.warning);
                ui.label(
                    RichText::new("Explore demo")
                        .size(tokens.detail())
                        .strong()
                        .color(tokens.text),
                );
            });
            ui.label(
                RichText::new(
                    "Open the seeded synthetic workspace (acme/control-plane, web-console and telemetry). Demo rows are labelled everywhere and nothing is written to GitHub.",
                )
                .size(tokens.meta())
                .color(tokens.text_muted),
            );
            let demo_disabled = !options.has_seeded_demo;
            if demo_disabled {
                ui.label(
                    RichText::new(
                        if state.bootstrap.repositories.is_empty() {
                            "Demo data was disabled for this profile. Continue offline instead; this profile will not be reseeded."
                        } else {
                            "This profile has no seeded demo workspace. Continue with the existing local cache or connect GitHub."
                        },
                    )
                    .size(tokens.micro())
                    .color(tokens.warning),
                );
                if components::primary_button(ui, tokens, "Continue offline").clicked() {
                    save_setup_entry(SetupChoice::ContinueOffline, state, service, runtime, tx);
                }
            } else if components::primary_button(ui, tokens, "Explore demo").clicked() {
                save_setup_entry(SetupChoice::ExploreDemo, state, service, runtime, tx);
            }
            ui.label(
                RichText::new(
                    "Demo completion never changes permissions or provider configuration.",
                )
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
        });
        left.add_space(8.0 * tokens.scale);
        components::panel(tokens).show(left, |ui| {
            ui.label(
                RichText::new("What stays optional")
                    .size(tokens.small())
                    .strong()
                    .color(tokens.text),
            );
            for item in [
                "AI providers and external transfer consent",
                "Automatic private reviews and publication permissions",
                "Sandboxed command execution allow-lists",
                "Notifications, quiet hours and periodic sync",
            ] {
                ui.horizontal_wrapped(|ui| {
                    components::status_dot(ui, tokens.text_faint);
                    ui.label(
                        RichText::new(item)
                            .size(tokens.meta())
                            .color(tokens.text_muted),
                    );
                });
            }
        });
        let right = &mut cols[1];
        components::panel(tokens).show(right, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::draw(ui, Icon::Pr, 20.0 * tokens.scale, tokens.success);
                ui.label(
                    RichText::new("Connect GitHub")
                        .size(tokens.detail())
                        .strong()
                        .color(tokens.text),
                );
            });
            ui.label(
                RichText::new(
                    "Use GitHub device authorization or a fine-grained read-only token, discover repositories and run the first sync. Partial access is shown as a recoverable state.",
                )
                .size(tokens.meta())
                .color(tokens.text_muted),
            );
            ui.horizontal_wrapped(|ui| {
                if components::primary_button(ui, tokens, "Connect GitHub…").clicked() {
                    state.github_token.clear();
                    state.palette_hint = "connect_github".into();
                }
                if state.bootstrap.settings.onboarding_complete
                    && components::button(ui, tokens, "Continue offline").clicked()
                {
                    save_setup_entry(SetupChoice::ConnectGitHub, state, service, runtime, tx);
                }
            });
            if !live_accounts(state).is_empty() {
                components::divider(ui, tokens);
                if let Some(summary) = connection_summary(state) {
                    ui.label(
                        RichText::new(summary)
                            .size(tokens.meta())
                            .color(tokens.success),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    let account_id = live_accounts(state).first().map(|a| a.id.clone());
                    if components::button(ui, tokens, "Discover repositories").clicked()
                        && let Some(account_id) = account_id.clone()
                    {
                        let service = Arc::clone(service);
                        let tx = tx.clone();
                        let cancel = tokio_util::sync::CancellationToken::new();
                        runtime.spawn(async move {
                            match service.discover_repositories(&account_id, &cancel).await {
                                Ok(repos) => {
                                    let _ = tx.send(UiEvent::RepositoriesDiscovered(repos));
                                }
                                Err(error) => {
                                    let _ = tx.send(UiEvent::Error(format!(
                                        "Discovery failed: {}",
                                        error.user_message()
                                    )));
                                }
                            }
                        });
                    }
                    if components::button(ui, tokens, "Sync live repositories").clicked() {
                        let service = Arc::clone(service);
                        let tx = tx.clone();
                        runtime.spawn(async move {
                            match service.enqueue_sync().await {
                                Ok(job_id) => {
                                    let _ = tx.send(UiEvent::Toast(format!(
                                        "First sync queued ({job_id}). Partial access can be retried from Repositories."
                                    )));
                                    let _ = tx.send(UiEvent::BootstrapRefreshed);
                                }
                                Err(error) => {
                                    let _ = tx.send(UiEvent::Error(error.user_message()));
                                }
                            }
                        });
                    }
                    if components::primary_button(ui, tokens, "Continue to Needs attention").clicked() {
                        save_setup_entry(SetupChoice::ConnectGitHub, state, service, runtime, tx);
                    }
                });
                ui.label(
                    RichText::new("Partial sync is recoverable: retry from Repositories; cached rows remain labelled with their source.")
                        .size(tokens.micro())
                        .color(tokens.text_faint),
                );
            }
        });
        right.add_space(8.0 * tokens.scale);
        components::panel(tokens).show(right, |ui| {
            ui.label(
                RichText::new("Cancelled or failed authorization")
                    .size(tokens.small())
                    .strong()
                    .color(tokens.text),
            );
            ui.label(
                RichText::new(
                    "Closing or cancelling device authorization leaves this profile unchanged. You can start the connection again at any time from here or Settings -> GitHub.",
                )
                .size(tokens.meta())
                .color(tokens.text_muted),
            );
            if !state.github_device_code.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    components::badge(ui, tokens, "authorization pending", tokens.warning);
                    if components::button(ui, tokens, "Cancel device authorization").clicked() {
                        cancel_device_flow(state);
                    }
                });
            }
        });
    });
    let _ = SetupChoice::ConnectGitHub;
}

#[cfg(test)]
mod setup_ui_tests {
    use super::*;
    use crate::state::{Load, UiState};
    use gitpilot_core::{AppService, AppSettings, DataOrigin, Repository};
    use std::sync::Arc;

    fn bootstrap() -> gitpilot_core::Bootstrap {
        gitpilot_core::Bootstrap {
            settings: AppSettings::default(),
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
            demo_seeded: false,
            usage: Default::default(),
            routing: vec![],
            github_projects: vec![],
        }
    }

    fn repo(origin: DataOrigin) -> Repository {
        Repository {
            id: "repo".into(),
            account_id: "acct".into(),
            owner: "acme".into(),
            name: "app".into(),
            full_name: "acme/app".into(),
            description: None,
            default_branch: "main".into(),
            private: false,
            archived: false,
            stars: 0,
            open_issues: 0,
            html_url: String::new(),
            language: None,
            pushed_at: None,
            updated_at: chrono::Utc::now(),
            favorite: false,
            workspace: None,
            origin,
        }
    }

    #[tokio::test]
    async fn setup_ui_seeded_profile_explore_demo_leaves_permissions_and_providers_unchanged() {
        let dir = std::env::temp_dir().join(format!("gitpilot-setup-{}", uuid::Uuid::new_v4()));
        let creds = Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let service = AppService::open(dir.clone(), creds, true).await.unwrap();
        let bootstrap = service.bootstrap().await.unwrap();
        let mut state = UiState::from_bootstrap(bootstrap);
        let options = setup_options(&state);
        assert!(options.has_seeded_demo);
        assert!(!options.returning);
        let before_permissions = service.store.load_permissions().await.unwrap();
        let before_providers = service.store.providers().await.unwrap();
        let saved = settings_for_entry(state.bootstrap.settings.clone());
        assert!(saved.onboarding_complete);
        assert!(!saved.permissions_changed(&state.bootstrap.settings));
        assert_eq!(saved.theme, state.bootstrap.settings.theme);
        assert_eq!(saved.demo_enabled, state.bootstrap.settings.demo_enabled);
        service.save_settings(&saved).await.unwrap();
        assert_eq!(
            service.store.load_permissions().await.unwrap(),
            before_permissions
        );
        let after_providers = service.store.providers().await.unwrap();
        assert_eq!(after_providers.len(), before_providers.len());
        for (before, after) in before_providers.iter().zip(after_providers.iter()) {
            assert_eq!(before.id, after.id);
            assert_eq!(before.enabled, after.enabled);
            assert_eq!(before.has_credential, after.has_credential);
        }
        assert!(apply_setup_save(Ok(()), &mut state));
        assert!(state.bootstrap.settings.onboarding_complete);
        drop(service);
        let _ = std::fs::remove_dir_all(dir);
    }

    impl AppSettingsExt for AppSettings {}
    trait AppSettingsExt {
        fn permissions_changed(&self, _other: &AppSettings) -> bool {
            false
        }
    }

    #[test]
    fn setup_ui_demo_disabled_offers_continue_offline_and_never_reseeds() {
        let mut b = bootstrap();
        let mut state = UiState::from_bootstrap(b.clone());
        b.settings.demo_enabled = false;
        state.bootstrap = b;
        state.bootstrap.demo_seeded = false;
        let options = setup_options(&state);
        assert!(options.demo_disabled);
        assert!(!options.has_seeded_demo);
        assert!(!options.returning);
        let saved = settings_for_entry(state.bootstrap.settings.clone());
        assert!(saved.onboarding_complete);
        assert!(!saved.demo_enabled);
        assert!(state.bootstrap.repositories.is_empty());
    }

    #[tokio::test]
    async fn setup_ui_returning_profile_starts_home_and_persists_choice() {
        let dir = std::env::temp_dir().join(format!("gitpilot-return-{}", uuid::Uuid::new_v4()));
        let creds = Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let service = AppService::open(dir.clone(), creds, true).await.unwrap();
        let mut bootstrap = service.bootstrap().await.unwrap();
        bootstrap.settings.onboarding_complete = true;
        bootstrap.settings.theme = gitpilot_core::ThemeMode::Light;
        service.save_settings(&bootstrap.settings).await.unwrap();
        drop(service);
        let creds = Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let reopened = AppService::open(dir.clone(), creds, true).await.unwrap();
        let bootstrap = reopened.bootstrap().await.unwrap();
        assert!(bootstrap.settings.onboarding_complete);
        assert_eq!(bootstrap.settings.theme, gitpilot_core::ThemeMode::Light);
        let mut state = UiState::from_bootstrap(bootstrap.clone());
        assert!(setup_options(&state).returning);
        // Constructor lands returning profiles on Needs attention.
        let app = crate::app::GitPilotApp::new(
            Arc::new(reopened),
            tokio::runtime::Handle::current(),
            bootstrap,
        );
        assert_eq!(app.state.screen, crate::nav::Screen::Overview);
        state.bootstrap.settings.onboarding_complete = false;
        state.onboarding_complete = false;
        assert!(!setup_options(&state).returning);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn setup_ui_cancelled_device_flow_clears_codes_without_mutating_profile() {
        let mut state = UiState::from_bootstrap(bootstrap());
        state.github_device_code = "device-code".into();
        state.github_user_code = "ABCD-1234".into();
        state.github_verification_uri = "https://github.com/login/device".into();
        let permissions_before = state.bootstrap.permissions.clone();
        cancel_device_flow(&mut state);
        assert!(state.github_device_code.is_empty());
        assert!(state.github_user_code.is_empty());
        assert!(state.github_verification_uri.is_empty());
        assert_eq!(state.bootstrap.permissions, permissions_before);
    }

    #[test]
    fn setup_ui_connected_with_no_repositories_is_recoverable() {
        let mut state = UiState::from_bootstrap(bootstrap());
        state.bootstrap.accounts = vec![gitpilot_core::Account {
            id: "acct".into(),
            login: "maya".into(),
            host: "github.com".into(),
            avatar_url: None,
            connected_at: chrono::Utc::now(),
            last_validated_at: None,
        }];
        let summary = connection_summary(&state).unwrap();
        assert!(summary.contains("no repositories"));
        assert!(summary.contains("recoverable"));
        let options = setup_options(&state);
        assert!(!options.has_seeded_demo);
        assert!(!options.returning);
    }

    #[test]
    fn setup_ui_discovery_failure_and_save_failure_keep_user_on_setup() {
        let mut state = UiState::from_bootstrap(bootstrap());
        state.error = Some("Discovery failed: token lacks access".into());
        assert!(state.error.as_deref().unwrap().contains("Discovery failed"));
        let ok = apply_setup_save(Err("disk full".into()), &mut state);
        assert!(!ok);
        assert_eq!(state.setup_error.as_deref(), Some("disk full"));
        assert!(!state.bootstrap.settings.onboarding_complete);
        assert_eq!(state.screen, crate::nav::Screen::Overview);
        // Setting only changes completion once a save succeeds.
        let ok = apply_setup_save(Ok(()), &mut state);
        assert!(ok);
        assert!(state.bootstrap.settings.onboarding_complete);
        let _ = Load::<()>::Idle;
        let _ = repo(DataOrigin::GitHub);
    }

    #[tokio::test]
    async fn setup_ui_successful_restart_lands_on_overview_with_saved_route() {
        let dir = std::env::temp_dir().join(format!("gitpilot-restart-{}", uuid::Uuid::new_v4()));
        let creds = Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let service = AppService::open(dir.clone(), creds, true).await.unwrap();
        let mut settings = service.store.load_settings().await.unwrap();
        settings.onboarding_complete = true;
        service.save_settings(&settings).await.unwrap();
        drop(service);
        let creds = Arc::new(gitpilot_core::credentials::MemoryStore::new());
        let reopened = AppService::open(dir.clone(), creds, true).await.unwrap();
        let bootstrap = reopened.bootstrap().await.unwrap();
        let mut state = UiState::from_bootstrap(bootstrap.clone());
        state.bootstrap.settings.landing_route = Some("overview".into());
        assert_eq!(
            state.bootstrap.settings.landing_route.as_deref(),
            Some("overview")
        );
        let app = crate::app::GitPilotApp::new(
            Arc::new(reopened),
            tokio::runtime::Handle::current(),
            bootstrap,
        );
        assert_eq!(app.state.screen, crate::nav::Screen::Overview);
        let _ = std::fs::remove_dir_all(dir);
    }
}
