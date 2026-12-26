use crate::nav::Screen;
use gitpilot_core::{
    Account, AiExplanation, AppSettings, AttentionSnapshot, Automation, AutomationRun, Bootstrap,
    Commit, Contributor, Issue, LocalRepository, LocalStatus, Notification, PrDetail, PrView,
    ProjectBrief, PullRequest, Repository, ReviewPolicy, ReviewRun, ReviewerRecommendation,
    SearchHit, WorkKey,
};
use std::collections::{BTreeSet, HashMap};

/// Async slot carrying the request ID that produced its state. Callers only
/// apply results whose ID and scope/key still match their own request.
#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading(_))
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }

    pub fn failed(&self) -> Option<&str> {
        match self {
            Self::Failed(message) => Some(message),
            _ => None,
        }
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn loading_id(&self) -> Option<u64> {
        match self {
            Self::Loading(id) => Some(*id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum QueueTab {
    #[default]
    AllWork,
    PullRequests,
    Issues,
}

impl QueueTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::AllWork => "All work",
            Self::PullRequests => "Pull requests",
            Self::Issues => "Issues",
        }
    }
}

/// Review draft identity is tied to the work item and exact head SHA. On a head
/// change text remains recoverable under the old key while previews/anchors are
/// invalidated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DraftKey {
    pub work_key: WorkKey,
    pub head_sha: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum BusyState {
    Loading(String),
}

#[allow(dead_code)]
impl BusyState {
    pub fn label(&self) -> &str {
        match self {
            Self::Loading(label) => label,
        }
    }
}

#[allow(dead_code)]
pub enum UiEvent {
    Bootstrap(Box<Bootstrap>),
    Error(String),
    Connected(Account),
    RepositoriesDiscovered(Vec<Repository>),
    SearchResults(Vec<SearchHit>),
    SavedViews(Vec<gitpilot_core::SavedView>),
    PrDetail(Box<PrDetail>),
    PrList {
        rows: Vec<PullRequest>,
        total: i64,
    },
    Explanation(AiExplanation),
    ReviewHistory(Vec<gitpilot_core::ReviewRun>),
    ReviewerRecommendations(Vec<gitpilot_core::ReviewerRecommendation>),
    Brief(ProjectBrief),
    Contributors(Vec<Contributor>),
    Commits(Vec<Commit>),
    CommitFiles(Vec<gitpilot_core::DiffFile>),
    CommitDetail(Box<gitpilot_core::Commit>),
    Issues(Vec<Issue>),
    Automations(Vec<Automation>),
    AutomationRuns(Vec<AutomationRun>),
    WebhookEvents(Vec<gitpilot_core::WebhookEventRecord>),
    Health(Vec<(String, String)>),
    LocalRepos(Vec<LocalRepository>),
    Milestones(Vec<(String, gitpilot_core::MilestoneSnapshot)>),
    SecurityAlerts(Vec<gitpilot_core::SecurityAlert>),
    ReleaseReport(Box<gitpilot_core::ReleaseReport>),
    LocalStatus(LocalStatus),
    LocalBranches {
        path: String,
        branches: Vec<String>,
    },
    LocalSearch(Vec<String>),
    RepositoryFile(String),
    CompareResult(String),
    Audit(Vec<gitpilot_core::AuditEvent>),
    Usage((i64, i64, f64)),
    Toast(String),
    CommandOutput(String),
    BootstrapRefreshed,
    Jobs(Vec<gitpilot_core::JobRecord>),
    Models(Vec<String>),
    EmbeddingStatus {
        enabled: bool,
        provider_id: Option<String>,
        count: i64,
    },
    FindingPublicationPreview(Vec<gitpilot_core::ReviewFindingPublication>),
    ChangeImpactSignals(Vec<gitpilot_core::ChangeImpactSignal>),
    BranchOverview(Vec<gitpilot_core::RepositoryBranch>),
    AiStreamDelta(String),
    DeviceFlow(Box<gitpilot_core::DeviceFlowStart>),
    DeviceFlowAuthorized(gitpilot_core::Account),
    AttentionLoaded {
        request_id: u64,
        repository_id: Option<String>,
        snapshot: Box<AttentionSnapshot>,
    },
    AttentionFailed {
        request_id: u64,
        repository_id: Option<String>,
        message: String,
    },
    DetailLoaded {
        request_id: u64,
        key: WorkKey,
        detail: Box<PrDetail>,
    },
    DetailFailed {
        request_id: u64,
        key: WorkKey,
        message: String,
    },
    RecommendationsLoaded {
        request_id: u64,
        key: WorkKey,
        rows: Vec<ReviewerRecommendation>,
    },
    RecommendationsFailed {
        request_id: u64,
        key: WorkKey,
        message: String,
    },
    ExplanationFor {
        request_id: u64,
        pr_id: String,
        explanation: Box<AiExplanation>,
    },
    IssueDetailLoaded {
        request_id: u64,
        key: WorkKey,
        issue: Box<Issue>,
    },
    IssueDetailFailed {
        request_id: u64,
        key: WorkKey,
        message: String,
    },
    PrListLoaded {
        request_id: u64,
        key: String,
        rows: Vec<PullRequest>,
        total: i64,
    },
    PrListFailed {
        request_id: u64,
        key: String,
        message: String,
    },
    IssuesLoaded {
        request_id: u64,
        key: String,
        rows: Vec<Issue>,
    },
    IssuesFailed {
        request_id: u64,
        key: String,
        message: String,
    },
    IssueCreated,
    IssueViews(Vec<gitpilot_core::SavedView>),
    ProjectCached {
        key: String,
        prs: Vec<PullRequest>,
        issues: Vec<Issue>,
    },
    CommitsLoaded {
        request_id: u64,
        key: String,
        rows: Vec<Commit>,
    },
    CommitsFailed {
        request_id: u64,
        key: String,
        message: String,
    },
    CommitDetailFor {
        request_id: u64,
        key: String,
        detail: Option<Box<Commit>>,
        files: Vec<gitpilot_core::DiffFile>,
    },
    AiStreamStart,
    AiStreamFinished,
}

pub fn attention_event_matches(
    state: &UiState,
    request_id: u64,
    repository_id: &Option<String>,
) -> bool {
    state.queue_request_id == request_id
        && state.queue.loading_id() == Some(request_id)
        && &state.repository_scope == repository_id
}

pub fn commits_event_matches(state: &UiState, request_id: u64, key: &str) -> bool {
    state.commits_request_id == request_id && state.commits_request_key == key
}

pub fn commit_detail_event_matches(state: &UiState, request_id: u64, key: &str) -> bool {
    state.commit_detail_request_id == request_id
        && state.commit_detail_request_key == key
        && state.selected_commit.as_deref() == Some(key)
}

pub fn list_event_matches(state: &UiState, request_id: u64, key: &str) -> bool {
    state.list_request_id == request_id
        && state.list_request_key == key
        && state.list.loading_id() == Some(request_id)
}

pub fn issues_event_matches(state: &UiState, request_id: u64, key: &str) -> bool {
    state.issues_request_id == request_id
        && state.issues_request_key == key
        && state.issues_list.loading_id() == Some(request_id)
}

/// A detail response is only applied when it matches the active request and
/// selected key; late successes or errors for A are ignored after switching to B.
pub fn detail_event_matches(state: &UiState, request_id: u64, key: &WorkKey) -> bool {
    state.detail_request_id == request_id && state.selected_key.as_ref() == Some(key)
}

pub fn explanation_event_matches(state: &UiState, request_id: u64, pr_id: &str) -> bool {
    state.explanation_request_id == request_id
        && state
            .selected_key
            .as_ref()
            .is_some_and(|key| key.object_id == pr_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    GitHub,
    Providers,
    Routing,
    Review,
    Privacy,
    Notifications,
    Sandbox,
    Data,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Overview,
    Files,
    Review,
    Commits,
    Checks,
    Discussion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum OnboardingStep {
    Welcome,
    GitHub,
    Repositories,
    Ai,
    Privacy,
    Review,
    Notifications,
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandPreset {
    Test,
    Clippy,
    FmtCheck,
}

#[allow(dead_code)]
pub struct UiState {
    pub bootstrap: Bootstrap,
    pub screen: Screen,
    pub busy: Option<BusyState>,
    pub syncing: bool,
    pub error: Option<String>,
    pub sidebar_collapsed: bool,
    pub global_search: String,
    pub repository_scope: Option<String>,
    pub selected_pr: Option<String>,
    pub selected_commit: Option<String>,
    pub commit_files: Vec<gitpilot_core::DiffFile>,
    pub compare_result: Option<String>,
    pub selected_commit_detail: Option<gitpilot_core::Commit>,
    pub pr_detail: Option<PrDetail>,
    pub pr_view: PrView,
    pub pr_page: usize,
    pub pr_search: String,
    pub pr_rows: Vec<PullRequest>,
    pub recent_search: Vec<SearchHit>,
    pub saved_pr_views: Vec<gitpilot_core::SavedView>,
    pub pr_total: i64,
    pub pr_loading: bool,
    pub diff_mode: DiffMode,
    pub diff_file: Option<String>,
    pub diff_show_generated: bool,
    pub diff_ignore_whitespace: bool,
    pub diff_search: String,
    pub diff_collapsed_hunks: std::collections::BTreeSet<String>,
    pub pr_tab: DetailTab,
    pub explanation: Option<AiExplanation>,
    pub explanation_depth: gitpilot_core::ExplanationDepth,
    pub review_run: Option<ReviewRun>,
    pub review_history: Vec<gitpilot_core::ReviewRun>,
    pub reviewer_recommendations: Vec<gitpilot_core::ReviewerRecommendation>,
    pub finding_publish_selection: std::collections::BTreeMap<String, bool>,
    pub finding_publish_summary: String,
    pub finding_publish_event: String,
    pub finding_publish_preview: Vec<gitpilot_core::ReviewFindingPublication>,
    pub change_impact_signals: Vec<gitpilot_core::ChangeImpactSignal>,
    pub branch_overview_repo: Option<String>,
    pub branch_overview: Vec<gitpilot_core::RepositoryBranch>,
    pub brief: Option<ProjectBrief>,
    pub contributors: Vec<Contributor>,
    pub commits: Vec<Commit>,
    pub commit_search: String,
    pub commit_compare_left: String,
    pub commit_compare_right: String,
    pub issues: Vec<Issue>,
    pub issue_open_only: bool,
    pub notifications: Vec<Notification>,
    pub jobs: Vec<gitpilot_core::JobRecord>,
    pub automations: Vec<Automation>,
    pub automation_runs: Vec<AutomationRun>,
    pub webhook_events: Vec<gitpilot_core::WebhookEventRecord>,
    pub automation_name: String,
    pub automation_trigger: String,
    pub automation_conditions: String,
    pub automation_actions: String,
    pub automation_dry_run: bool,
    pub automation_enabled: bool,
    pub health: Vec<(String, String)>,
    pub local_repos: Vec<LocalRepository>,
    pub local_command_output: Option<String>,
    pub local_branches: Vec<String>,
    pub local_branches_repo: Option<String>,
    pub local_search_query: String,
    pub local_search_results: Vec<String>,
    pub source_preview: Option<(String, String)>,
    pub review_comment_body: String,
    pub review_comment_path: Option<String>,
    pub review_comment_line: Option<i64>,
    pub milestones: Vec<(String, gitpilot_core::MilestoneSnapshot)>,
    pub security_alerts: Vec<gitpilot_core::SecurityAlert>,
    pub release_report: Option<gitpilot_core::ReleaseReport>,
    pub release_repository: Option<String>,
    pub release_tag: String,
    pub release_name: String,
    pub release_draft: bool,
    pub release_prerelease: bool,
    pub local_status: Option<LocalStatus>,
    pub local_path: String,
    pub audit: Vec<gitpilot_core::AuditEvent>,
    pub settings_tab: SettingsTab,
    pub onboarding_step: OnboardingStep,
    pub onboarding_complete: bool,
    pub show_shortcuts: bool,
    pub github_host: String,
    pub github_token: String,
    pub github_client_id: String,
    pub github_device_code: String,
    pub github_user_code: String,
    pub github_verification_uri: String,
    pub provider_api_key: String,
    pub provider_model_edit: String,
    pub provider_endpoint_edit: String,
    pub provider_embedding_model_edit: String,
    pub provider_models: Vec<String>,
    pub native_notification_status: String,
    pub selected_provider: Option<String>,
    pub routing_drafts: Vec<gitpilot_core::RoutingPolicy>,
    pub review_policy_draft: ReviewPolicy,
    pub review_submit_event: String,
    pub review_submit_body: String,
    pub ai_question: String,
    pub ai_answer: Option<AiExplanation>,
    pub ai_stream_text: String,
    pub ai_stream_enabled: bool,
    pub ai_use_provider: bool,
    pub embedding_status: String,
    pub embedding_provider: Option<String>,
    pub issue_title: String,
    pub issue_body: String,
    pub issue_repository: Option<String>,
    pub issue_labels: String,
    pub confirmed_delete: String,
    pub confirm_action: Option<String>,
    pub account_menu: bool,
    pub palette_hint: String,
    // Shell geometry and navigation
    pub rail_override: Option<bool>,
    pub more_tools_open: bool,
    pub palette_search_selected: usize,
    pub last_shortcut_filter: bool,
    // Async slots keyed by monotonic request IDs
    pub next_request_id: u64,
    pub queue_request_id: u64,
    pub queue: Load<AttentionSnapshot>,
    pub queue_last_good: Option<AttentionSnapshot>,
    pub queue_request_scope: Option<String>,
    pub selected_detail: Load<Box<PrDetail>>,
    pub detail_last_good: Option<Box<PrDetail>>,
    pub detail_request_id: u64,
    pub recommendations: Load<Vec<ReviewerRecommendation>>,
    pub list: Load<Vec<PullRequest>>,
    pub list_last_good: Vec<PullRequest>,
    pub list_request_id: u64,
    pub list_request_key: String,
    pub list_key: String,
    pub issues_list: Load<Vec<Issue>>,
    pub issues_last_good: Vec<Issue>,
    pub issues_request_id: u64,
    pub issues_request_key: String,
    pub issues_key: String,
    pub saved_issue_views_requested: bool,
    pub saved_views_requested: bool,
    pub branch_overview_loading: bool,
    pub branch_overview_loaded_for: Option<String>,
    pub request_filter_focus: bool,
    pub queue_tab: QueueTab,
    pub queue_filter: Option<gitpilot_core::Group>,
    pub queue_search: String,
    pub selected_key: Option<WorkKey>,
    pub detail_open: bool,
    pub detail_tab: DetailTab,
    pub origin_screen: Option<Screen>,
    pub origin_queue_tab: QueueTab,
    pub origin_queue_filter: Option<gitpilot_core::Group>,
    pub origin_search: String,
    pub origin_page: usize,
    pub saved_scroll_offset: f32,
    pub list_scroll_offset: f32,
    pub focus_id: Option<String>,
    pub restore_focus_id: Option<String>,
    pub highlight_tab: Option<DetailTab>,
    // Review drafts keyed by work item + head SHA
    pub review_text_drafts: HashMap<DraftKey, String>,
    pub finding_selections: HashMap<DraftKey, BTreeSet<String>>,
    pub review_preview_key: Option<DraftKey>,
    pub review_preview_visible: bool,
    // Work list UI
    pub pr_page_size: usize,
    pub pr_saved_scope: Option<String>,
    pub issues_search: String,
    pub issue_composer_open: bool,
    pub issue_composer_target: Option<String>,
    pub issue_composer_confirm: bool,
    pub issue_composer_error: Option<String>,
    pub saved_issue_views: Vec<gitpilot_core::SavedView>,
    // Project selection
    pub selected_project_id: Option<String>,
    pub selected_project_item: Option<String>,
    pub project_cache_key: Option<String>,
    pub project_cached_prs: Vec<PullRequest>,
    pub project_cached_issues: Vec<Issue>,
    pub milestones_requested: bool,
    pub projects_tab: u8,
    pub project_group_repo: Option<String>,
    pub project_group_name: String,
    pub project_board_view: bool,
    pub project_repo_filter: Option<String>,
    // Settings drafts and setup
    pub settings_draft_json: Option<String>,
    pub settings_dirty: bool,
    pub setup_sync_status: Option<String>,
    pub setup_error: Option<String>,
    pub confirm_text: String,
    pub explanation_request_id: u64,
    pub issue_detail: Load<Issue>,
    pub issue_detail_request_id: u64,
    pub settings_draft: Option<AppSettings>,
    pub permission_draft: Option<gitpilot_core::PermissionPolicy>,
    pub settings_draft_tab: Option<SettingsTab>,
    pub health_requested: bool,
    pub setup_choice_saved: bool,
    // Secondary tool request state
    pub commits_request_id: u64,
    pub commits_key: String,
    pub commits_request_key: String,
    pub commits_requested: bool,
    pub commit_detail_request_id: u64,
    pub commit_detail_request_key: String,
    pub commit_detail_key: String,
    pub contributors_requested: bool,
    pub signals_requested: bool,
    pub security_requested: bool,
    pub embedding_requested: bool,
    pub automations_requested: bool,
    pub webhooks_requested: bool,
    pub local_repos_requested: bool,
    pub local_branches_loaded_for: Option<String>,
    pub ai_cancel: Option<tokio_util::sync::CancellationToken>,
    pub ai_stream_active: bool,
}

impl UiState {
    pub fn from_bootstrap(bootstrap: Bootstrap) -> Self {
        let pr_view = PrView::All;
        let notifications = bootstrap.notifications.clone();
        let routing_drafts = bootstrap.routing.clone();
        let onboarding_complete = bootstrap.settings.onboarding_complete;
        Self {
            bootstrap,
            screen: Screen::Overview,
            busy: None,
            syncing: false,
            error: None,
            sidebar_collapsed: false,
            global_search: String::new(),
            repository_scope: None,
            selected_pr: None,
            selected_commit: None,
            commit_files: vec![],
            compare_result: None,
            selected_commit_detail: None,
            pr_detail: None,
            pr_view,
            pr_page: 0,
            pr_search: String::new(),
            pr_rows: vec![],
            recent_search: vec![],
            saved_pr_views: vec![],
            pr_total: 0,
            pr_loading: false,
            diff_mode: DiffMode::Unified,
            diff_file: None,
            diff_show_generated: false,
            diff_ignore_whitespace: false,
            diff_search: String::new(),
            diff_collapsed_hunks: std::collections::BTreeSet::new(),
            pr_tab: DetailTab::Overview,
            explanation: None,
            explanation_depth: gitpilot_core::ExplanationDepth::Detailed,
            review_run: None,
            review_history: vec![],
            reviewer_recommendations: vec![],
            finding_publish_selection: std::collections::BTreeMap::new(),
            finding_publish_summary: String::new(),
            finding_publish_event: "COMMENT".into(),
            finding_publish_preview: vec![],
            change_impact_signals: vec![],
            branch_overview_repo: None,
            branch_overview: vec![],
            brief: None,
            contributors: vec![],
            commits: vec![],
            commit_search: String::new(),
            commit_compare_left: String::new(),
            commit_compare_right: String::new(),
            issues: vec![],
            issue_open_only: true,
            notifications,
            jobs: vec![],
            automations: vec![],
            automation_runs: vec![],
            webhook_events: vec![],
            automation_name: "Notify on PR updates".into(),
            automation_trigger: "pr_opened".into(),
            automation_conditions: "repository:any".into(),
            automation_actions: "create_notification".into(),
            automation_dry_run: true,
            automation_enabled: false,
            health: vec![],
            local_repos: vec![],
            local_command_output: None,
            local_branches: vec![],
            local_branches_repo: None,
            local_search_query: String::new(),
            local_search_results: vec![],
            source_preview: None,
            review_comment_body: String::new(),
            review_comment_path: None,
            review_comment_line: None,
            milestones: vec![],
            security_alerts: vec![],
            release_report: None,
            release_repository: None,
            release_tag: String::new(),
            release_name: String::new(),
            release_draft: true,
            release_prerelease: false,
            local_status: None,
            local_path: String::new(),
            audit: vec![],
            settings_tab: SettingsTab::Appearance,
            onboarding_step: OnboardingStep::Welcome,
            onboarding_complete,
            show_shortcuts: false,
            github_host: "github.com".into(),
            github_token: String::new(),
            github_client_id: String::new(),
            github_device_code: String::new(),
            github_user_code: String::new(),
            github_verification_uri: String::new(),
            provider_api_key: String::new(),
            provider_model_edit: String::new(),
            provider_endpoint_edit: String::new(),
            provider_embedding_model_edit: String::new(),
            provider_models: vec![],
            native_notification_status: "checking native delivery…".into(),
            selected_provider: None,
            routing_drafts,
            review_policy_draft: ReviewPolicy::default(),
            review_submit_event: "COMMENT".into(),
            review_submit_body: String::new(),
            ai_question: String::new(),
            ai_answer: None,
            ai_stream_text: String::new(),
            ai_stream_enabled: true,
            ai_use_provider: false,
            embedding_status: "Embedding index not checked".into(),
            embedding_provider: None,
            issue_title: String::new(),
            issue_body: String::new(),
            issue_repository: None,
            issue_labels: String::new(),
            confirmed_delete: String::new(),
            confirm_action: None,
            account_menu: false,
            palette_hint: String::new(),
            rail_override: None,
            more_tools_open: false,
            palette_search_selected: 0,
            last_shortcut_filter: false,
            next_request_id: 0,
            queue_request_id: 0,
            queue: Load::Idle,
            queue_last_good: None,
            queue_request_scope: None,
            selected_detail: Load::Idle,
            detail_last_good: None,
            detail_request_id: 0,
            recommendations: Load::Idle,
            list: Load::Idle,
            list_last_good: vec![],
            list_request_id: 0,
            list_request_key: String::new(),
            list_key: String::new(),
            issues_list: Load::Idle,
            issues_last_good: vec![],
            issues_request_id: 0,
            issues_request_key: String::new(),
            issues_key: String::new(),
            saved_issue_views_requested: false,
            saved_views_requested: false,
            branch_overview_loading: false,
            branch_overview_loaded_for: None,
            request_filter_focus: false,
            queue_tab: QueueTab::AllWork,
            queue_filter: None,
            queue_search: String::new(),
            selected_key: None,
            detail_open: false,
            detail_tab: DetailTab::Overview,
            origin_screen: None,
            origin_queue_tab: QueueTab::AllWork,
            origin_queue_filter: None,
            origin_search: String::new(),
            origin_page: 0,
            saved_scroll_offset: 0.0,
            list_scroll_offset: 0.0,
            focus_id: None,
            restore_focus_id: None,
            highlight_tab: None,
            review_text_drafts: HashMap::new(),
            finding_selections: HashMap::new(),
            review_preview_key: None,
            review_preview_visible: false,
            pr_page_size: 40,
            pr_saved_scope: None,
            issues_search: String::new(),
            issue_composer_open: false,
            issue_composer_target: None,
            issue_composer_confirm: false,
            issue_composer_error: None,
            saved_issue_views: vec![],
            selected_project_id: None,
            selected_project_item: None,
            project_cache_key: None,
            project_cached_prs: vec![],
            project_cached_issues: vec![],
            milestones_requested: false,
            projects_tab: 0,
            project_group_repo: None,
            project_group_name: String::new(),
            project_board_view: true,
            project_repo_filter: None,
            settings_draft_json: None,
            settings_dirty: false,
            setup_sync_status: None,
            setup_error: None,
            confirm_text: String::new(),
            explanation_request_id: 0,
            issue_detail: Load::Idle,
            issue_detail_request_id: 0,
            settings_draft: None,
            permission_draft: None,
            settings_draft_tab: None,
            health_requested: false,
            setup_choice_saved: false,
            commits_request_id: 0,
            commits_key: String::new(),
            commits_request_key: String::new(),
            commits_requested: false,
            commit_detail_request_id: 0,
            commit_detail_request_key: String::new(),
            commit_detail_key: String::new(),
            contributors_requested: false,
            signals_requested: false,
            security_requested: false,
            embedding_requested: false,
            automations_requested: false,
            webhooks_requested: false,
            local_repos_requested: false,
            local_branches_loaded_for: None,
            ai_cancel: None,
            ai_stream_active: false,
        }
    }

    /// Allocate a monotonic request ID. Never resets for the process lifetime.
    pub fn next_request(&mut self) -> u64 {
        self.next_request_id = self.next_request_id.wrapping_add(1);
        self.next_request_id
    }
}
