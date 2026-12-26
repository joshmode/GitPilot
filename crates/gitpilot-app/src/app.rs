use crate::components;
use crate::icons::{self, Icon};
use crate::layout;
use crate::nav::{self, Screen, TopBarActions, TopBarInfo};
use crate::navigation;
use crate::screens;
use crate::state::{BusyState, DetailTab, Load, UiEvent, UiState};
use crate::theme::{self, Theme, Tokens};
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, AppSettings, Bootstrap, ThemeMode, WorkKey, WorkKind};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

pub struct GitPilotApp {
    pub(crate) service: Arc<AppService>,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) tx: mpsc::UnboundedSender<UiEvent>,
    rx: mpsc::UnboundedReceiver<UiEvent>,
    pub(crate) state: UiState,
    pub(crate) tokens: Tokens,
    shutdown: CancellationToken,
    last_tick: Instant,
    last_sync_tick: Instant,
    last_device_poll: Instant,
    sync_inflight: bool,
    last_automation_tick: Instant,
    started: Instant,
    pub(crate) modal: Modal,
    palette: Option<Palette>,
    scope_picker: bool,
    toast: Option<(String, bool, Instant)>,
    last_theme: Theme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    None,
    ConnectGitHub,
    Notifications,
    Jobs,
    Shortcuts,
    ReviewPolicy,
    ProviderSetup,
    ConfirmDelete,
    ConfirmLineComment,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Palette {
    pub query: String,
    pub results: Vec<gitpilot_core::SearchHit>,
    pub selected: usize,
    pub kind: PaletteKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PaletteKind {
    Command,
    Search,
}

impl GitPilotApp {
    pub fn new(
        service: Arc<AppService>,
        runtime: tokio::runtime::Handle,
        bootstrap: Bootstrap,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let theme = theme_for(&bootstrap.settings);
        let tokens = Tokens::for_theme(
            theme,
            bootstrap.settings.font_scale,
            &bootstrap.settings.density,
        );
        let mut state = UiState::from_bootstrap(bootstrap);
        if !state.bootstrap.settings.onboarding_complete {
            state.screen = Screen::Onboarding;
        }
        state.native_notification_status =
            gitpilot_core::native_notifications::status().label().into();
        #[cfg(debug_assertions)]
        apply_qa_view_from_env(&mut state, &service);
        Self {
            service,
            runtime,
            tx,
            rx,
            state,
            tokens,
            shutdown: CancellationToken::new(),
            last_tick: Instant::now(),
            last_sync_tick: Instant::now(),
            last_device_poll: Instant::now(),
            sync_inflight: false,
            last_automation_tick: Instant::now(),
            started: Instant::now(),
            modal: Modal::None,
            palette: None,
            scope_picker: false,
            toast: None,
            last_theme: theme,
        }
    }

    pub(crate) fn refresh(&mut self) {
        self.state.busy = Some(BusyState::Loading("Refreshing workspace data".into()));
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match service.bootstrap().await {
                Ok(bootstrap) => {
                    let _ = tx.send(UiEvent::Bootstrap(Box::new(bootstrap)));
                }
                Err(error) => {
                    error!(%error, "bootstrap refresh failed");
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }

    pub(crate) fn connect_github(&mut self, token: String, host: String) {
        if token.trim().is_empty() {
            self.state.error = Some("Enter a GitHub access token.".into());
            return;
        }
        self.state
            .busy
            .replace(BusyState::Loading("Validating GitHub credential".into()));
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match service.connect_github(&token, &host).await {
                Ok(account) => {
                    let _ = tx.send(UiEvent::Connected(account));
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }

    pub(crate) fn discover(&mut self, account_id: String) {
        self.state
            .busy
            .replace(BusyState::Loading("Discovering repositories".into()));
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        let cancel = self.shutdown.child_token();
        self.runtime.spawn(async move {
            match service.discover_repositories(&account_id, &cancel).await {
                Ok(repos) => {
                    let _ = tx.send(UiEvent::RepositoriesDiscovered(repos));
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }

    fn sync_now(&mut self) {
        if self.sync_inflight
            || self.state.bootstrap.accounts.is_empty()
            || self
                .state
                .bootstrap
                .accounts
                .iter()
                .all(|account| account.id == "account-0001")
        {
            return;
        }
        self.sync_inflight = true;
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match service.enqueue_sync().await {
                Ok(job_id) => {
                    let _ = tx.send(UiEvent::Toast(format!(
                        "Network sync queued ({job_id}); cached rows stay visible while it runs."
                    )));
                    let _ = tx.send(UiEvent::BootstrapRefreshed);
                }
                Err(error) => {
                    let _ = tx.send(UiEvent::Error(error.user_message()));
                }
            }
        });
    }

    pub(crate) fn refresh_jobs(&mut self, _ctx: &egui::Context) {
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if let Ok(jobs) = service.store.jobs(100).await {
                let _ = tx.send(UiEvent::Jobs(jobs));
            }
        });
    }

    pub(crate) fn load_attention(&mut self) {
        let request_id = self.state.next_request();
        let scope = self.state.repository_scope.clone();
        self.state.queue_request_id = request_id;
        self.state.queue_request_scope = scope.clone();
        self.state.queue = Load::Loading(request_id);
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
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

    pub(crate) fn load_selected_detail(&mut self, key: &WorkKey) {
        let request_id = self.state.next_request();
        self.state.detail_request_id = request_id;
        self.state.selected_detail = Load::Loading(request_id);
        self.state.recommendations = Load::Loading(request_id);
        if key.kind != WorkKind::Pr {
            self.state.selected_detail = Load::Idle;
            self.state.recommendations = Load::Idle;
            return;
        }
        let pr_id = key.object_id.clone();
        let key_clone = key.clone();
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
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

    fn apply_scope(&mut self, scope: Option<String>) {
        if self.state.repository_scope == scope {
            return;
        }
        self.state.repository_scope = scope.clone();
        crate::screens::projects::invalidate_stale_release_draft(&mut self.state);
        self.state.pr_page = 0;
        self.state.pr_rows.clear();
        self.state.issues.clear();
        self.state.commits.clear();
        self.state.milestones.clear();
        self.state.security_alerts.clear();
        self.state.queue = Load::Idle;
        self.state.queue_last_good = None;
        self.state.list = Load::Idle;
        self.state.list_last_good.clear();
        self.state.issues_list = Load::Idle;
        self.state.issues_key.clear();
        self.state.issues_last_good.clear();
        self.state.selected_detail = Load::Idle;
        self.state.detail_last_good = None;
        self.state.recommendations = Load::Idle;
        if let Some(key) = self.state.selected_key.clone()
            && let Some(repo) = scope.as_ref()
            && &key.repository_id != repo
        {
            let screen = self.state.screen;
            navigation::leave_detail(&mut self.state, screen);
            self.state.selected_key = None;
        }
        if let Some(selected) = self.state.selected_pr.clone()
            && let Some(repo) = scope.as_ref()
            && self
                .state
                .bootstrap
                .repositories
                .iter()
                .find(|row| row.id == selected || format!("gh-pr-{}", row.id) == selected)
                .is_some_and(|row| &row.id != repo)
        {
            self.state.selected_pr = None;
            self.state.pr_detail = None;
        }
        if self.state.screen == Screen::Overview && !self.state.detail_open {
            self.load_attention();
        }
    }

    fn navigate_to(&mut self, screen: Screen) {
        if screen == self.state.screen && !self.state.detail_open {
            return;
        }
        if self.state.detail_open {
            navigation::leave_detail(&mut self.state, screen);
        } else {
            self.state.screen = screen;
        }
        self.state.selected_pr = None;
        self.state.pr_detail = None;
        self.state.selected_commit = None;
        if screen == Screen::Overview {
            // Invalidate on entry; the next update requests exactly one snapshot.
            self.state.queue = Load::Idle;
        }
        if screen == Screen::PullRequests {
            self.state.list = Load::Idle;
            self.state.list_key.clear();
        }
        if screen == Screen::Issues {
            self.state.issues_list = Load::Idle;
            self.state.issues_key.clear();
        }
        if screen == Screen::Repositories {
            self.state.branch_overview_repo = None;
            self.state.branch_overview.clear();
        }
    }

    fn apply_bootstrap(&mut self, ctx: &egui::Context, bootstrap: Bootstrap) {
        let theme = theme_for(&bootstrap.settings);
        let scale = bootstrap.settings.font_scale;
        let density = bootstrap.settings.density.clone();
        self.state.bootstrap = bootstrap;
        self.state.notifications = self.state.bootstrap.notifications.clone();
        self.state.jobs = self.state.bootstrap.jobs.clone();
        self.state.native_notification_status =
            gitpilot_core::native_notifications::status().label().into();
        self.tokens = Tokens::for_theme(theme, scale, &density);
        self.last_theme = theme;
        theme::install(ctx, theme, scale, &density);
        self.state.queue = Load::Idle;
        self.state.list = Load::Idle;
        self.state.issues_list = Load::Idle;
        self.state.selected_detail = Load::Idle;
        self.state.recommendations = Load::Idle;
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if let Ok(items) = service.store.recent_items(24).await {
                let _ = tx.send(UiEvent::SearchResults(items));
            }
        });
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                UiEvent::Bootstrap(bootstrap) => {
                    let screen = self.state.screen;
                    self.apply_bootstrap(ctx, *bootstrap);
                    self.state.screen = screen;
                }
                UiEvent::Error(message) => {
                    self.state.ai_stream_active = false;
                    self.state.error = Some(message);
                    self.state.busy = None;
                    self.state.syncing = false;
                    self.sync_inflight = false;
                }
                UiEvent::Connected(account) => {
                    self.state.bootstrap.accounts.push(account.clone());
                    self.state.busy = None;
                    self.modal = Modal::None;
                    self.toast = Some((
                        format!("Connected {}", account.login),
                        false,
                        Instant::now(),
                    ));
                    self.refresh();
                }
                UiEvent::RepositoriesDiscovered(repos) => {
                    self.state.busy = None;
                    self.toast = Some((
                        format!("Discovered {} repositories.", repos.len()),
                        false,
                        Instant::now(),
                    ));
                    self.refresh();
                }
                UiEvent::Toast(message) => {
                    self.state.busy = None;
                    self.toast = Some((message, false, Instant::now()));
                }
                UiEvent::CommandOutput(output) => {
                    self.state.busy = None;
                    self.state.local_command_output = Some(output);
                }
                UiEvent::BootstrapRefreshed => {
                    self.state.busy = None;
                    self.sync_inflight = false;
                    self.refresh();
                }
                UiEvent::Jobs(jobs) => {
                    self.state.jobs = jobs;
                }
                UiEvent::Models(models) => {
                    self.state.provider_models = models;
                }
                UiEvent::EmbeddingStatus {
                    enabled,
                    provider_id,
                    count,
                } => {
                    self.state.embedding_provider = provider_id;
                    self.state.embedding_status = if enabled {
                        format!("hybrid retrieval enabled · {count} embeddings")
                    } else {
                        format!("FTS5 only · {count} embeddings cached")
                    };
                }
                UiEvent::FindingPublicationPreview(rows) => {
                    self.state.finding_publish_preview = rows;
                }
                UiEvent::ChangeImpactSignals(signals) => {
                    self.state.change_impact_signals = signals;
                }
                UiEvent::BranchOverview(branches) => {
                    self.state.branch_overview_loading = false;
                    self.state.branch_overview_loaded_for = self.state.branch_overview_repo.clone();
                    self.state.branch_overview = branches;
                }
                UiEvent::AiStreamDelta(delta) => {
                    self.state.ai_stream_text.push_str(&delta);
                }
                UiEvent::DeviceFlow(start) => {
                    self.state.github_device_code = start.device_code.clone();
                    self.state.github_user_code = start.user_code.clone();
                    self.state.github_verification_uri = start.verification_uri.clone();
                    let _ = webbrowser::open(&start.verification_uri);
                    self.toast = Some((
                        format!("Authorize GitPilot using code {}", start.user_code),
                        false,
                        Instant::now(),
                    ));
                }
                UiEvent::DeviceFlowAuthorized(account) => {
                    self.state.bootstrap.accounts.push(account.clone());
                    self.state.github_device_code.clear();
                    self.state.github_user_code.clear();
                    self.modal = Modal::None;
                    self.toast = Some((
                        format!("Connected {}", account.login),
                        false,
                        Instant::now(),
                    ));
                    self.refresh();
                }
                UiEvent::SearchResults(hits) => {
                    self.state.recent_search = hits.clone();
                    if let Some(palette) = &mut self.palette {
                        palette.results = hits;
                        palette.selected = 0;
                    }
                }
                UiEvent::SavedViews(views) => {
                    self.state.saved_pr_views = views;
                }
                UiEvent::PrDetail(detail) => {
                    if self.state.selected_pr.as_deref() == Some(detail.pull_request.id.as_str()) {
                        if let Some(run) = detail.latest_review_run.clone() {
                            self.state.review_run = Some(run);
                        }
                        self.state.pr_detail = Some(*detail);
                        self.state.busy = None;
                    }
                }
                UiEvent::ReviewHistory(runs) => {
                    self.state.review_history = runs;
                }
                UiEvent::ReviewerRecommendations(rows) => {
                    self.state.reviewer_recommendations = rows;
                }
                UiEvent::PrList { rows, total } => {
                    self.state.pr_rows = rows;
                    self.state.pr_total = total;
                    self.state.pr_loading = false;
                }
                UiEvent::PrListLoaded {
                    request_id,
                    key,
                    rows,
                    total,
                } => {
                    if crate::state::list_event_matches(&self.state, request_id, &key) {
                        self.state.pr_rows = rows.clone();
                        self.state.pr_total = total;
                        self.state.pr_loading = false;
                        self.state.list_last_good = rows.clone();
                        self.state.list = Load::Ready(rows);
                    }
                }
                UiEvent::PrListFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if crate::state::list_event_matches(&self.state, request_id, &key) {
                        self.state.pr_loading = false;
                        self.state.list = Load::Failed(message);
                    }
                }
                UiEvent::IssuesLoaded {
                    request_id,
                    key,
                    rows,
                } => {
                    if crate::state::issues_event_matches(&self.state, request_id, &key) {
                        self.state.issues = rows.clone();
                        self.state.issues_last_good = rows.clone();
                        self.state.issues_list = Load::Ready(rows);
                    }
                }
                UiEvent::IssuesFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if crate::state::issues_event_matches(&self.state, request_id, &key) {
                        self.state.issues_list = Load::Failed(message);
                    }
                }
                UiEvent::IssueCreated => {
                    self.state.issue_composer_open = false;
                    self.state.issue_composer_confirm = false;
                    self.state.issue_composer_error = None;
                    self.state.issue_title.clear();
                    self.state.issue_body.clear();
                    self.state.issue_labels.clear();
                    self.state.confirm_text.clear();
                }
                UiEvent::IssueViews(views) => {
                    self.state.saved_issue_views = views;
                }
                UiEvent::ProjectCached { key, prs, issues } => {
                    if self.state.project_cache_key.as_deref() == Some(key.as_str()) {
                        self.state.project_cached_prs = prs;
                        self.state.project_cached_issues = issues;
                    }
                }
                UiEvent::CommitsLoaded {
                    request_id,
                    key,
                    rows,
                } => {
                    if crate::state::commits_event_matches(&self.state, request_id, &key) {
                        self.state.commits = rows;
                        self.state.commits_requested = true;
                        self.state.busy = None;
                    }
                }
                UiEvent::CommitsFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if crate::state::commits_event_matches(&self.state, request_id, &key) {
                        self.state.commits_requested = true;
                        self.state.error = Some(message);
                        self.state.busy = None;
                    }
                }
                UiEvent::CommitDetailFor {
                    request_id,
                    key,
                    detail,
                    files,
                } => {
                    if crate::state::commit_detail_event_matches(&self.state, request_id, &key) {
                        self.state.commit_files = files;
                        if let Some(detail) = detail {
                            self.state.selected_commit_detail = Some(*detail);
                        }
                        self.state.busy = None;
                    }
                }
                UiEvent::Explanation(explanation) => {
                    self.state.ai_stream_active = false;
                    self.state.explanation = Some(explanation);
                    self.state.busy = None;
                }
                UiEvent::AiStreamStart => {
                    self.state.ai_stream_active = true;
                }
                UiEvent::AiStreamFinished => {
                    self.state.ai_stream_active = false;
                }
                UiEvent::Brief(brief) => {
                    self.state.brief = Some(brief);
                    self.state.busy = None;
                }
                UiEvent::Contributors(contributors) => {
                    self.state.contributors = contributors;
                    self.state.busy = None;
                }
                UiEvent::Commits(commits) => {
                    self.state.commits = commits;
                    self.state.busy = None;
                }
                UiEvent::CommitFiles(files) => {
                    self.state.commit_files = files;
                    self.state.busy = None;
                }
                UiEvent::CommitDetail(commit) => {
                    self.state.selected_commit_detail = Some(*commit);
                    self.state.busy = None;
                }
                UiEvent::Issues(issues) => {
                    self.state.issues = issues;
                    self.state.busy = None;
                }
                UiEvent::Automations(automations) => {
                    self.state.automations = automations;
                    self.state.busy = None;
                }
                UiEvent::AutomationRuns(runs) => {
                    self.state.automation_runs = runs;
                }
                UiEvent::WebhookEvents(events) => {
                    self.state.webhook_events = events;
                }
                UiEvent::Health(health) => {
                    self.state.health_requested = true;
                    self.state.health = health;
                    self.state.busy = None;
                }
                UiEvent::LocalRepos(repos) => {
                    self.state.local_repos = repos;
                    self.state.busy = None;
                }
                UiEvent::Milestones(rows) => {
                    self.state.milestones = rows;
                    self.state.milestones_requested = true;
                }
                UiEvent::SecurityAlerts(alerts) => {
                    self.state.security_alerts = alerts;
                }
                UiEvent::ReleaseReport(report) => {
                    self.state.release_report = Some(*report);
                }
                UiEvent::LocalStatus(status) => {
                    self.state.local_status = Some(status);
                    self.state.busy = None;
                }
                UiEvent::LocalBranches { path, branches } => {
                    self.state.local_branches_loaded_for = Some(path.clone());
                    self.state.local_branches = branches;
                    self.state.local_branches_repo = Some(path);
                }
                UiEvent::LocalSearch(results) => {
                    self.state.local_search_results = results;
                }
                UiEvent::RepositoryFile(content) => {
                    if let Some((_, value)) = &mut self.state.source_preview {
                        *value = content;
                    }
                    self.state.busy = None;
                }
                UiEvent::CompareResult(result) => {
                    self.state.compare_result = Some(result);
                }
                UiEvent::Audit(events) => {
                    self.state.audit = events;
                    self.state.busy = None;
                }
                UiEvent::Usage((tokens, requests, cost)) => {
                    self.state.bootstrap.usage.tokens = tokens;
                    self.state.bootstrap.usage.requests = requests;
                    self.state.bootstrap.usage.estimated_cost_usd = cost;
                }
                UiEvent::AttentionLoaded {
                    request_id,
                    repository_id,
                    snapshot,
                } => {
                    if crate::state::attention_event_matches(
                        &self.state,
                        request_id,
                        &repository_id,
                    ) {
                        self.state.queue_last_good = Some((*snapshot).clone());
                        self.state.queue = Load::Ready(*snapshot);
                        // Reconcile removed selection to nearest visible row.
                        if let Some(snapshot) = self.state.queue.ready() {
                            let visible = navigation::filter_queue(
                                snapshot,
                                self.state.queue_tab,
                                self.state.queue_filter,
                                &self.state.queue_search,
                            );
                            navigation::ensure_visible_selection(
                                &mut self.state.selected_key,
                                &visible,
                                !layout::panes(
                                    ctx.screen_rect().width(),
                                    self.tokens.scale,
                                    self.state.rail_override,
                                )
                                .separate_detail,
                            );
                        }
                    }
                }
                UiEvent::AttentionFailed {
                    request_id,
                    repository_id,
                    message,
                } => {
                    if crate::state::attention_event_matches(
                        &self.state,
                        request_id,
                        &repository_id,
                    ) {
                        self.state.queue = Load::Failed(message);
                    }
                }
                UiEvent::DetailLoaded {
                    request_id,
                    key,
                    detail,
                } => {
                    if crate::state::detail_event_matches(&self.state, request_id, &key) {
                        self.state.detail_last_good = Some(detail.clone());
                        self.state.selected_detail = Load::Ready(detail);
                    }
                }
                UiEvent::DetailFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if crate::state::detail_event_matches(&self.state, request_id, &key) {
                        self.state.selected_detail = Load::Failed(message);
                    }
                }
                UiEvent::RecommendationsLoaded {
                    request_id,
                    key,
                    rows,
                } => {
                    if crate::state::detail_event_matches(&self.state, request_id, &key) {
                        self.state.recommendations = Load::Ready(rows);
                    }
                }
                UiEvent::RecommendationsFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if crate::state::detail_event_matches(&self.state, request_id, &key) {
                        self.state.recommendations = Load::Failed(message);
                    }
                }
                UiEvent::ExplanationFor {
                    request_id,
                    pr_id,
                    explanation,
                } => {
                    if crate::state::explanation_event_matches(&self.state, request_id, &pr_id) {
                        self.state.explanation = Some(*explanation);
                    }
                }
                UiEvent::IssueDetailLoaded {
                    request_id,
                    key,
                    issue,
                } => {
                    if self.state.issue_detail_request_id == request_id
                        && self.state.selected_key.as_ref() == Some(&key)
                    {
                        self.state.issue_detail = Load::Ready(*issue);
                    }
                }
                UiEvent::IssueDetailFailed {
                    request_id,
                    key,
                    message,
                } => {
                    if self.state.issue_detail_request_id == request_id
                        && self.state.selected_key.as_ref() == Some(&key)
                    {
                        self.state.issue_detail = Load::Failed(message);
                    }
                }
            }
        }
    }

    fn open_palette(&mut self, kind: PaletteKind) {
        self.palette = Some(Palette {
            query: String::new(),
            results: self.state.recent_search.clone(),
            selected: 0,
            kind,
        });
    }

    fn command_palette(&mut self, ctx: &egui::Context) {
        let Some(mut palette) = self.palette.take() else {
            return;
        };
        let mut keep_open = true;
        let mut open_screen: Option<Screen> = None;
        let mut open_hit: Option<gitpilot_core::SearchHit> = None;
        let screen = ctx.screen_rect();
        let width = (620.0 * self.tokens.scale).min(screen.width() - 32.0);
        let max_height = (screen.height() - 140.0 * self.tokens.scale).max(240.0);
        egui::Window::new("command_palette")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0 * self.tokens.scale])
            .fixed_size([width, 0.0])
            .max_height(max_height)
            .frame(components::modal_frame(&self.tokens))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icons::draw(
                        ui,
                        Icon::Search,
                        18.0 * self.tokens.scale,
                        self.tokens.text_muted,
                    );
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut palette.query)
                            .id(egui::Id::new("palette_query"))
                            .hint_text(
                                "Search destinations, issues, pull requests and repositories",
                            )
                            .desired_width(f32::INFINITY)
                            .font(self.tokens.font_body()),
                    );
                    response.request_focus();
                    if response.changed() && palette.query.trim().len() >= 2 {
                        let service = Arc::clone(&self.service);
                        let tx = self.tx.clone();
                        let query = palette.query.clone();
                        self.runtime.spawn(async move {
                            match service.search(&query, None).await {
                                Ok(hits) => {
                                    let _ = tx.send(UiEvent::SearchResults(hits));
                                }
                                Err(error) => {
                                    let _ = tx.send(UiEvent::Error(error.user_message()));
                                }
                            }
                        });
                    }
                });
                let needle = palette.query.trim().to_ascii_lowercase();
                let destination_matches: Vec<nav::RouteSpec> = nav::commands()
                    .into_iter()
                    .filter(|route| {
                        needle.is_empty() || route.label.to_ascii_lowercase().contains(&needle)
                    })
                    .collect();
                let total = destination_matches.len() + palette.results.len().min(12);
                if total == 0 {
                    ui.add_space(8.0 * self.tokens.scale);
                    components::loading(ui, &self.tokens, "No matches");
                }
                if palette.selected >= total {
                    palette.selected = total.saturating_sub(1);
                }
                if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) && total > 0 {
                    palette.selected = (palette.selected + 1) % total;
                }
                if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) && total > 0 {
                    palette.selected = (palette.selected + total - 1) % total;
                }
                egui::ScrollArea::vertical()
                    .id_salt("palette_results")
                    .max_height(max_height - 120.0 * self.tokens.scale)
                    .show(ui, |ui| {
                        if !destination_matches.is_empty() {
                            ui.label(
                                RichText::new("DESTINATIONS")
                                    .size(self.tokens.micro())
                                    .color(self.tokens.text_faint),
                            );
                        }
                        for (index, route) in destination_matches.iter().enumerate() {
                            let selected = index == palette.selected;
                            components::cluster_row(
                                ui,
                                &self.tokens,
                                route.label,
                                "Open destination",
                                "",
                                selected,
                                Some(route.icon),
                                if selected {
                                    self.tokens.accent
                                } else {
                                    self.tokens.text_muted
                                },
                                None,
                                self.tokens.text_faint,
                            );
                            let clicked = ui.input(|input| {
                                input
                                    .pointer
                                    .interact_pos()
                                    .is_some_and(|pos| ui.min_rect().contains(pos))
                            });
                            let _ = clicked;
                            // Use a clickable overlay row response by re-drawing a
                            // selectable button next to the visual row.
                            if ui
                                .interact(
                                    egui::Rect::from_min_size(
                                        ui.cursor().min
                                            - egui::vec2(0.0, self.tokens.hit_height() + 20.0),
                                        egui::vec2(
                                            ui.available_width(),
                                            self.tokens.hit_height() + 24.0,
                                        ),
                                    ),
                                    egui::Id::new(("palette_route", index)),
                                    egui::Sense::click(),
                                )
                                .clicked()
                            {
                                open_screen = Some(route.screen);
                                keep_open = false;
                            }
                        }
                        if !palette.results.is_empty() {
                            ui.label(
                                RichText::new("OBJECTS")
                                    .size(self.tokens.micro())
                                    .color(self.tokens.text_faint),
                            );
                        }
                        for (offset, hit) in palette.results.iter().take(12).enumerate() {
                            let index = destination_matches.len() + offset;
                            let selected = index == palette.selected;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}  ·  {}", hit.kind, hit.title))
                                        .size(self.tokens.font_small().size)
                                        .color(if selected {
                                            self.tokens.accent
                                        } else {
                                            self.tokens.text
                                        }),
                                );
                                ui.label(
                                    RichText::new(&hit.subtitle)
                                        .size(self.tokens.micro())
                                        .color(self.tokens.text_faint),
                                );
                            });
                            if ui
                                .interact(
                                    egui::Rect::from_min_size(
                                        ui.cursor().min - egui::vec2(0.0, 22.0 * self.tokens.scale),
                                        egui::vec2(ui.available_width(), 24.0 * self.tokens.scale),
                                    ),
                                    egui::Id::new(("palette_hit", offset)),
                                    egui::Sense::click(),
                                )
                                .clicked()
                            {
                                open_hit = Some(hit.clone());
                                keep_open = false;
                            }
                        }
                    });
                if total > 0 && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    if palette.selected < destination_matches.len() {
                        open_screen = Some(destination_matches[palette.selected].screen);
                    } else if let Some(hit) = palette
                        .results
                        .get(palette.selected - destination_matches.len())
                        .cloned()
                    {
                        open_hit = Some(hit);
                    }
                    keep_open = false;
                }
                ui.label(
                    RichText::new("Up/Down move   Enter open   Esc close")
                        .size(self.tokens.micro())
                        .color(self.tokens.text_faint),
                );
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    keep_open = false;
                }
            });
        if let Some(screen) = open_screen {
            self.navigate_to(screen);
        }
        if let Some(hit) = open_hit {
            self.open_search_hit(hit);
        }
        if keep_open {
            self.palette = Some(palette);
        }
    }

    fn scope_picker_modal(&mut self, ctx: &egui::Context) {
        if !self.scope_picker {
            return;
        }
        let mut close = false;
        let mut choice: Option<Option<String>> = None;
        let screen = ctx.screen_rect();
        let width = (420.0 * self.tokens.scale).min(screen.width() - 32.0);
        egui::Window::new("scope_picker")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0 * self.tokens.scale])
            .fixed_size([width, 0.0])
            .frame(components::modal_frame(&self.tokens))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Repository scope")
                            .size(self.tokens.headline())
                            .strong()
                            .color(self.tokens.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if components::text_button(ui, &self.tokens, "Close").clicked() {
                            close = true;
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("scope_picker_scroll")
                    .max_height((screen.height() - 180.0 * self.tokens.scale).max(160.0))
                    .show(ui, |ui| {
                        if components::cluster_row(
                            ui,
                            &self.tokens,
                            "All repositories",
                            "Cross-repository cached work",
                            "",
                            self.state.repository_scope.is_none(),
                            Some(Icon::Repo),
                            self.tokens.text_muted,
                            None,
                            self.tokens.text_faint,
                        )
                        .clicked()
                        {
                            choice = Some(None);
                        }
                        for repo in &self.state.bootstrap.repositories {
                            if components::cluster_row(
                                ui,
                                &self.tokens,
                                &repo.full_name,
                                &format!(
                                    "{} · {} last sync",
                                    components::label_origin(&repo.origin),
                                    self.state
                                        .bootstrap
                                        .dashboard
                                        .health
                                        .iter()
                                        .find(|row| row.repository_id == repo.id)
                                        .and_then(|row| row.last_synced_at)
                                        .map(components::short_time)
                                        .unwrap_or_else(|| "never".into())
                                ),
                                "",
                                self.state.repository_scope.as_ref() == Some(&repo.id),
                                Some(Icon::Repo),
                                self.tokens.text_muted,
                                None,
                                self.tokens.text_faint,
                            )
                            .clicked()
                            {
                                choice = Some(Some(repo.id.clone()));
                            }
                        }
                    });
            });
        if close {
            self.scope_picker = false;
        }
        if let Some(choice) = choice {
            self.scope_picker = false;
            self.apply_scope(choice);
        }
    }

    fn open_search_hit(&mut self, hit: gitpilot_core::SearchHit) {
        match hit.kind.as_str() {
            "pull_request" => {
                if self.state.detail_open {
                    navigation::leave_detail(&mut self.state, Screen::PullRequests);
                } else {
                    self.state.screen = Screen::PullRequests;
                }
                self.state.selected_pr = Some(hit.id.clone());
                self.state.pr_detail = None;
                let repository_id = hit.repository_id.clone().unwrap_or_default();
                let key = WorkKey::pr(repository_id, hit.id);
                navigation::open_item(&mut self.state, key, DetailTab::Overview);
                let _ = self.state.selected_key.clone().map(|key| {
                    self.load_selected_detail(&key);
                });
            }
            "issue" => {
                if self.state.detail_open {
                    navigation::leave_detail(&mut self.state, Screen::Issues);
                } else {
                    self.state.screen = Screen::Issues;
                }
                let repository_id = hit.repository_id.clone().unwrap_or_default();
                let key = WorkKey::issue(repository_id, hit.id);
                navigation::open_item(&mut self.state, key, DetailTab::Overview);
            }
            "commit" => {
                self.navigate_to(Screen::Commits);
                self.state.selected_commit = Some(hit.id);
            }
            "repository" => {
                self.navigate_to(Screen::Repositories);
                self.apply_scope(Some(hit.id));
            }
            "knowledge" => self.navigate_to(Screen::AiWorkspace),
            _ => {}
        }
    }

    fn toggle_theme(&mut self) {
        let target = if self.tokens.dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.state.bootstrap.settings.theme = target;
        let settings = self.state.bootstrap.settings.clone();
        let service = Arc::clone(&self.service);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if let Err(error) = service.save_settings(&settings).await {
                let _ = tx.send(UiEvent::Error(error.user_message()));
            }
        });
    }

    fn keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        let editing = ctx.wants_keyboard_input();
        let mut resolved = Vec::new();
        ctx.input(|input| {
            for key in [
                egui::Key::K,
                egui::Key::F,
                egui::Key::R,
                egui::Key::B,
                egui::Key::Comma,
                egui::Key::P,
                egui::Key::Escape,
            ] {
                if input.key_pressed(key)
                    && let Some(command) = nav::resolve_shortcut(key, input.modifiers, editing)
                {
                    resolved.push(command);
                }
            }
        });
        for command in resolved {
            match command {
                nav::ShortcutCommand::OpenSearch => self.open_palette(PaletteKind::Command),
                nav::ShortcutCommand::FilterList => {
                    self.state.request_filter_focus = true;
                }
                nav::ShortcutCommand::Refresh => self.refresh(),
                nav::ShortcutCommand::ToggleRail => {
                    let panes = layout::panes(
                        ctx.screen_rect().width(),
                        self.tokens.scale,
                        self.state.rail_override,
                    );
                    self.state.rail_override = Some(!panes.collapsed);
                    self.state.sidebar_collapsed = !panes.collapsed;
                }
                nav::ShortcutCommand::Navigate(screen) => self.navigate_to(screen),
                nav::ShortcutCommand::CloseLayer => {
                    if self.modal != Modal::None {
                        self.modal = Modal::None;
                    } else if self.palette.is_some() {
                        self.palette = None;
                    } else if self.scope_picker {
                        self.scope_picker = false;
                    } else if self.state.detail_open {
                        navigation::back(&mut self.state);
                        if self.state.selected_detail.is_idle()
                            && self.state.screen == Screen::PullRequests
                            && self.state.pr_detail.is_none()
                            && let Some(pr_id) = self.state.selected_pr.clone()
                        {
                            self.state.selected_pr = None;
                            let _ = pr_id;
                        }
                    } else if self.state.confirm_action.is_some() {
                        self.state.confirm_action = None;
                    } else if self.state.issue_composer_open {
                        self.state.issue_composer_open = false;
                    }
                }
            }
        }
    }

    fn top_bar_actions(&mut self, ctx: &egui::Context, actions: &TopBarActions) {
        if actions.open_search {
            self.open_palette(PaletteKind::Command);
        }
        if actions.open_scope {
            self.scope_picker = true;
        }
        if actions.open_notifications {
            self.modal = Modal::Notifications;
        }
        if actions.open_jobs {
            self.refresh_jobs(ctx);
            self.modal = Modal::Jobs;
        }
        if actions.open_theme {
            self.toggle_theme();
        }
        if actions.toggle_sidebar {
            let panes = layout::panes(
                ctx.screen_rect().width(),
                self.tokens.scale,
                self.state.rail_override,
            );
            self.state.rail_override = Some(!panes.collapsed);
            self.state.sidebar_collapsed = !panes.collapsed;
        }
        if actions.open_account {
            self.modal = Modal::ConnectGitHub;
        }
    }

    /// Trigger background loads only on Idle transitions; calling this every
    /// frame never spawns duplicate requests.
    pub(crate) fn trigger_pending_loads(&mut self) {
        if self.state.screen == Screen::Overview && self.state.queue.is_idle() {
            self.load_attention();
        }
        if self.state.detail_open
            && self
                .state
                .selected_key
                .as_ref()
                .is_some_and(|key| key.kind == WorkKind::Pr)
            && self.state.selected_detail.is_idle()
            && let Some(key) = self.state.selected_key.clone()
        {
            self.load_selected_detail(&key);
        }
        if self.state.detail_open
            && self
                .state
                .selected_key
                .as_ref()
                .is_some_and(|key| key.kind == WorkKind::Issue)
            && self.state.issue_detail.is_idle()
            && let Some(key) = self.state.selected_key.clone()
        {
            crate::screens::inspector::request_issue_detail(
                &mut self.state,
                &self.service,
                &self.runtime,
                &self.tx,
                &key,
            );
        }
    }

    fn source_label(&self) -> (&'static str, eframe::egui::Color32) {
        let repos = &self.state.bootstrap.repositories;
        if repos.is_empty() {
            return ("No data source", self.tokens.text_muted);
        }
        let has_demo = repos
            .iter()
            .any(|repo| repo.origin == gitpilot_core::DataOrigin::Demo);
        let has_github = repos
            .iter()
            .any(|repo| repo.origin == gitpilot_core::DataOrigin::GitHub);
        if has_demo && has_github {
            ("Mixed origins", self.tokens.warning)
        } else if has_demo {
            ("Demo data", self.tokens.warning)
        } else if has_github {
            ("Live GitHub", self.tokens.success)
        } else {
            ("Local Git", self.tokens.info)
        }
    }
}

impl eframe::App for GitPilotApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.state.palette_hint == "review_policy" {
            self.state.palette_hint.clear();
            self.modal = Modal::ReviewPolicy;
        } else if self.state.palette_hint == "provider_setup" {
            self.state.palette_hint.clear();
            self.modal = Modal::ProviderSetup;
        } else if self.state.palette_hint == "connect_github" {
            self.state.palette_hint.clear();
            self.modal = Modal::ConnectGitHub;
        } else if self.state.confirm_action.as_deref() == Some("delete_all") {
            self.state.confirm_action = None;
            self.modal = Modal::ConfirmDelete;
        } else if self.state.confirm_action.as_deref() == Some("publish_line_comment") {
            self.state.confirm_action = None;
            self.modal = Modal::ConfirmLineComment;
        } else if self.state.confirm_action.as_deref() == Some("publish_findings") {
            // Rendered inline by review detail with selected findings.
        }
        self.handle_events(ctx);
        self.keyboard_shortcuts(ctx);
        if self.last_tick.elapsed() > Duration::from_secs(2) {
            self.last_tick = Instant::now();
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        let interval = self.state.bootstrap.settings.sync_interval_minutes.max(1) as u64;
        if self.state.bootstrap.demo_seeded
            && self
                .state
                .bootstrap
                .accounts
                .iter()
                .all(|a| a.id == "account-0001")
        {
            // Demo fixture accounts have no live GitHub credentials.
        } else if self.last_sync_tick.elapsed() >= Duration::from_secs(interval * 60)
            && !self.state.bootstrap.accounts.is_empty()
        {
            self.last_sync_tick = Instant::now();
            self.sync_now();
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        if self.state.bootstrap.permissions.scheduled_automations
            && self.last_automation_tick.elapsed() >= Duration::from_secs(15 * 60)
        {
            self.last_automation_tick = Instant::now();
            let service = Arc::clone(&self.service);
            let tx = self.tx.clone();
            self.runtime.spawn(async move {
                match service.run_scheduled_automations().await {
                    Ok(count) if count > 0 => {
                        let _ = tx.send(UiEvent::Toast(format!(
                            "Scheduled automations completed {count} run(s)."
                        )));
                        let _ = tx.send(UiEvent::BootstrapRefreshed);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        if let Some((_, _, when)) = &self.toast
            && when.elapsed() > Duration::from_secs(5)
        {
            self.toast = None;
        }
        if !self.state.github_device_code.is_empty()
            && self.last_device_poll.elapsed() > Duration::from_secs(5)
        {
            self.last_device_poll = Instant::now();
            let service = Arc::clone(&self.service);
            let tx = self.tx.clone();
            let host = self.state.github_host.clone();
            let device_code = self.state.github_device_code.clone();
            self.runtime.spawn(async move {
                match service.poll_github_device_flow(&host, &device_code).await {
                    Ok(gitpilot_core::DeviceFlowPoll::Authorized(account)) => {
                        let _ = tx.send(UiEvent::DeviceFlowAuthorized(account));
                    }
                    Ok(gitpilot_core::DeviceFlowPoll::Expired) => {
                        let _ = tx.send(UiEvent::Error(
                            "GitHub device authorization expired; start again.".into(),
                        ));
                    }
                    Ok(gitpilot_core::DeviceFlowPoll::Denied) => {
                        let _ = tx.send(UiEvent::Error(
                            "GitHub device authorization was denied.".into(),
                        ));
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let _ = tx.send(UiEvent::Error(error.user_message()));
                    }
                }
            });
        }
        let desired_theme = theme_for(&self.state.bootstrap.settings);
        if desired_theme != self.last_theme {
            self.tokens = Tokens::for_theme(
                desired_theme,
                self.state.bootstrap.settings.font_scale,
                &self.state.bootstrap.settings.density,
            );
            self.last_theme = desired_theme;
            theme::install(
                ctx,
                desired_theme,
                self.state.bootstrap.settings.font_scale,
                &self.state.bootstrap.settings.density,
            );
        }
        // Trigger loads only on the Idle transition; a loading or ready slot
        // renders without spawning another request every frame.
        self.trigger_pending_loads();
        let viewport_width = ctx.screen_rect().width();
        let panes = layout::panes(viewport_width, self.tokens.scale, self.state.rail_override);
        self.state.sidebar_collapsed = panes.collapsed;
        let unread = self
            .state
            .notifications
            .iter()
            .filter(|n| n.read_at.is_none())
            .count() as i64;
        let jobs_active = self
            .state
            .bootstrap
            .jobs
            .iter()
            .filter(|job| job.state == "running" || job.state == "queued")
            .count();
        let header_height = layout::HEADER_HEIGHT * self.tokens.scale.clamp(0.9, 1.15);
        egui::TopBottomPanel::top("top_bar")
            .exact_height(header_height)
            .frame(
                egui::Frame::new()
                    .fill(self.tokens.bg)
                    .stroke(egui::Stroke::new(1.0_f32, self.tokens.border))
                    .inner_margin(egui::Margin::symmetric(14, 4)),
            )
            .show(ctx, |ui| {
                let (source_label, source_color) = self.source_label();
                let sync_label = if self.state.syncing {
                    "Syncing GitHub…".to_string()
                } else if let Some(time) = self.state.bootstrap.dashboard.last_synced_at {
                    format!("Synced {}", components::short_time(time))
                } else if self.state.bootstrap.repositories.is_empty() {
                    "No repositories".to_string()
                } else {
                    "Never synced".to_string()
                };
                let scope_icon = if self.state.screen == Screen::Projects {
                    Icon::Board
                } else {
                    Icon::Repo
                };
                let scope_label = if self.state.screen == Screen::Projects {
                    self.state
                        .selected_project_id
                        .as_ref()
                        .and_then(|id| {
                            self.state
                                .bootstrap
                                .github_projects
                                .iter()
                                .find(|project| &project.id == id)
                        })
                        .map(|project| format!("{} / {}", project.owner_login, project.title))
                        .unwrap_or_else(|| "Projects".into())
                } else {
                    self.state
                        .repository_scope
                        .as_ref()
                        .and_then(|id| {
                            self.state
                                .bootstrap
                                .repositories
                                .iter()
                                .find(|repo| &repo.id == id)
                        })
                        .map(|repo| repo.full_name.clone())
                        .unwrap_or_else(|| "All repositories".into())
                };
                let info = TopBarInfo {
                    scope_label: &scope_label,
                    scope_icon,
                    source_label,
                    source_color,
                    sync_label: &sync_label,
                    jobs_active,
                    unread,
                    collapsed: panes.collapsed,
                    dark: self.tokens.dark,
                };
                let actions = nav::top_bar(ui, &self.tokens, &info);
                self.top_bar_actions(ctx, &actions);
            });
        let rail_width = panes.rail;
        egui::SidePanel::left("sidebar")
            .resizable(true)
            .default_width(rail_width)
            .width_range(if panes.collapsed {
                rail_width..=layout::RAIL_COLLAPSED * self.tokens.scale + 18.0
            } else {
                rail_width..=300.0 * self.tokens.scale
            })
            .frame(
                egui::Frame::new()
                    .fill(self.tokens.sidebar)
                    .stroke(egui::Stroke::new(1.0_f32, self.tokens.border))
                    .inner_margin(egui::Margin::symmetric(
                        if panes.collapsed { 8 } else { 12 },
                        2,
                    )),
            )
            .show(ctx, |ui| {
                let active = self.state.screen;
                let repositories = self.state.bootstrap.repositories.clone();
                let queue_count = self
                    .state
                    .queue
                    .ready()
                    .or(self.state.queue_last_good.as_ref())
                    .map(|snapshot| snapshot.total() as i64);
                let account = self
                    .state
                    .bootstrap
                    .accounts
                    .iter()
                    .find(|account| {
                        self.state
                            .bootstrap
                            .settings
                            .account_login
                            .as_deref()
                            .is_none_or(|login| login == account.login)
                    })
                    .or_else(|| self.state.bootstrap.accounts.first())
                    .cloned();
                let action = nav::sidebar(
                    ui,
                    &self.tokens,
                    active,
                    panes.collapsed,
                    &repositories,
                    self.state.repository_scope.as_deref(),
                    queue_count,
                    self.state.more_tools_open,
                    account.as_ref().map(|account| account.login.as_str()),
                    account.as_ref().map(|account| account.host.as_str()),
                );
                if action.toggle_more {
                    self.state.more_tools_open = !self.state.more_tools_open;
                }
                if action.open_search {
                    self.open_palette(PaletteKind::Command);
                }
                if action.open_account {
                    self.modal = Modal::ConnectGitHub;
                }
                if let Some(scope) = action.scope {
                    self.apply_scope(scope);
                }
                if let Some(screen) = action.screen {
                    self.navigate_to(screen);
                }
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.tokens.bg)
                    .inner_margin(egui::Margin::symmetric(
                        (24.0 * self.tokens.scale) as i8,
                        (16.0 * self.tokens.scale) as i8,
                    )),
            )
            .show(ctx, |ui| {
                if let Some(error) = self.state.error.clone() {
                    let mut retry = false;
                    components::error_banner(ui, &self.tokens, &error, &mut retry);
                    if retry {
                        self.state.error = None;
                        self.refresh();
                    }
                }
                screens::show(
                    ui,
                    ctx,
                    &mut self.state,
                    &self.tokens,
                    &self.service,
                    &self.runtime,
                    &self.tx,
                );
            });
        if self.state.show_shortcuts {
            self.modal = Modal::Shortcuts;
            self.state.show_shortcuts = false;
        }
        self.modals(ctx);
        self.command_palette(ctx);
        self.scope_picker_modal(ctx);
        if let Some((message, is_error, _)) = &self.toast {
            egui::Area::new(egui::Id::new("toast"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -20.0])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(self.tokens.surface)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if *is_error {
                                self.tokens.danger
                            } else {
                                self.tokens.border_strong
                            },
                        ))
                        .corner_radius(7)
                        .inner_margin(egui::Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(message)
                                    .size(self.tokens.font_small().size)
                                    .color(self.tokens.text),
                            );
                        });
                });
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown.cancel();
        info!(uptime = ?self.started.elapsed(), "GitPilot exiting");
    }
}

fn theme_for(settings: &AppSettings) -> Theme {
    match settings.theme {
        ThemeMode::Light => Theme::Light,
        ThemeMode::Dark => Theme::Dark,
        ThemeMode::System => Theme::Dark,
    }
}

/// Debug-only native screenshot/QA view selector. It only changes in-memory
/// navigation state for an isolated profile; no network, permission, provider
/// or write behavior changes. Release builds do not include this path.
#[cfg(debug_assertions)]
fn apply_qa_view_from_env(state: &mut UiState, service: &Arc<AppService>) {
    let Ok(view) = std::env::var("GITPILOT_QA_VIEW") else {
        return;
    };
    let pr_key = |repo: &str, id: &str| gitpilot_core::WorkKey::pr(repo, id);
    match view.as_str() {
        "overview" => {
            state.screen = Screen::Overview;
        }
        "overview:empty" => {
            state.screen = Screen::Overview;
            state.queue_search = "no-matching-work".into();
        }
        "review:412:checks" => {
            state.screen = Screen::Overview;
            state.selected_key = Some(pr_key("repo-0001", "pr-412"));
            state.selected_pr = Some("pr-412".into());
            state.origin_screen = Some(Screen::Overview);
            state.detail_open = true;
            state.detail_tab = DetailTab::Checks;
        }
        "review:412:files" => {
            state.screen = Screen::Overview;
            state.selected_key = Some(pr_key("repo-0001", "pr-412"));
            state.selected_pr = Some("pr-412".into());
            state.origin_screen = Some(Screen::Overview);
            state.detail_open = true;
            state.detail_tab = DetailTab::Files;
        }
        "review:412:review" => {
            state.screen = Screen::Overview;
            state.selected_key = Some(pr_key("repo-0001", "pr-412"));
            state.selected_pr = Some("pr-412".into());
            state.origin_screen = Some(Screen::Overview);
            state.detail_open = true;
            state.detail_tab = DetailTab::Review;
        }
        "review:412:confirm" => {
            state.screen = Screen::Overview;
            state.selected_key = Some(pr_key("repo-0001", "pr-412"));
            state.selected_pr = Some("pr-412".into());
            state.origin_screen = Some(Screen::Overview);
            state.detail_open = true;
            state.detail_tab = DetailTab::Review;
            state.confirm_action = Some("submit_review".into());
        }
        "review:288:discussion" => {
            state.screen = Screen::Overview;
            state.selected_key = Some(pr_key("repo-0002", "pr-288"));
            state.selected_pr = Some("pr-288".into());
            state.origin_screen = Some(Screen::Overview);
            state.detail_open = true;
            state.detail_tab = DetailTab::Discussion;
        }
        "projects:board" => {
            state.screen = Screen::Projects;
            state.projects_tab = 0;
            state.project_board_view = true;
            state.selected_project_id = Some("PVT_fixture".into());
        }
        "projects:list" => {
            state.screen = Screen::Projects;
            state.projects_tab = 0;
            state.project_board_view = false;
            state.selected_project_id = Some("PVT_fixture".into());
        }
        "settings:privacy" => {
            state.screen = Screen::Settings;
            state.settings_tab = crate::state::SettingsTab::Privacy;
        }
        "setup" => {
            state.screen = Screen::Onboarding;
            state.bootstrap.settings.onboarding_complete = false;
            state.onboarding_complete = false;
        }
        "scope:empty" => {
            // Used with a profile that has no cached work in scope; nothing
            // is fabricated when no matching repository exists.
            state.screen = Screen::Overview;
            state.repository_scope = Some("missing-repo".into());
        }
        _ => {}
    }
    let _ = service;
}
