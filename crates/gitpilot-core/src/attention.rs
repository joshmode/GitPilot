//! Deterministic cross-repository attention queue derived only from local
//! cached work. Nothing here contacts the network or invents evidence.

use crate::domain::*;
use crate::error::Result;
use crate::store::Store;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const STALE_AFTER_DAYS: i64 = crate::intelligence::STALE_DAYS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    Pr,
    Issue,
}

impl WorkKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pr => "Pull request",
            Self::Issue => "Issue",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WorkKey {
    pub kind: WorkKind,
    pub repository_id: String,
    pub object_id: String,
}

impl WorkKey {
    pub fn pr(repository_id: impl Into<String>, object_id: impl Into<String>) -> Self {
        Self {
            kind: WorkKind::Pr,
            repository_id: repository_id.into(),
            object_id: object_id.into(),
        }
    }

    pub fn issue(repository_id: impl Into<String>, object_id: impl Into<String>) -> Self {
        Self {
            kind: WorkKind::Issue,
            repository_id: repository_id.into(),
            object_id: object_id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Blocked,
    AwaitingReview,
    Stale,
    Unassigned,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Blocked,
        Group::AwaitingReview,
        Group::Stale,
        Group::Unassigned,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blocked => "Blocked",
            Self::AwaitingReview => "Awaiting review",
            Self::Stale => "Stale",
            Self::Unassigned => "Unassigned",
        }
    }

    pub fn from_reason(reason: Reason) -> Group {
        match reason {
            Reason::CheckFailure
            | Reason::Conflict
            | Reason::BlockedMerge
            | Reason::ChangesRequested => Group::Blocked,
            Reason::ReviewPending => Group::AwaitingReview,
            Reason::Stale => Group::Stale,
            Reason::Unassigned => Group::Unassigned,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    CheckFailure,
    Conflict,
    BlockedMerge,
    ChangesRequested,
    ReviewPending,
    Stale,
    Unassigned,
}

#[allow(non_upper_case_globals)]
impl Reason {
    // Compatibility aliases for callers using equivalent names.
    pub const CheckFailed: Self = Self::CheckFailure;
    pub const RequestedChanges: Self = Self::ChangesRequested;
    pub const MergeBlocked: Self = Self::BlockedMerge;

    pub fn label(self) -> &'static str {
        match self {
            Self::CheckFailure => "Checks failed",
            Self::Conflict => "Merge conflict",
            Self::BlockedMerge => "Merge blocked",
            Self::ChangesRequested => "Changes requested",
            Self::ReviewPending => "Review pending",
            Self::Stale => "Stale",
            Self::Unassigned => "Unassigned",
        }
    }

    pub fn group(self) -> Group {
        Group::from_reason(self)
    }

    pub fn is_concrete_blocker(self) -> bool {
        matches!(
            self,
            Self::CheckFailure | Self::Conflict | Self::BlockedMerge | Self::ChangesRequested
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueRow {
    pub key: WorkKey,
    pub group: Group,
    pub reasons: Vec<Reason>,
    pub title: String,
    pub number: i64,
    pub author: String,
    pub updated_at: DateTime<Utc>,
    pub origin: DataOrigin,
    pub repository_name: String,
    pub draft: bool,
    pub requested_reviewers: Vec<String>,
    pub assignees: Vec<String>,
    pub milestone: Option<String>,
    pub body: String,
    pub observation: Observation,
    pub html_url: String,
}

impl QueueRow {
    pub fn is_draft(&self) -> bool {
        self.draft
    }

    pub fn review_request_label(&self) -> Option<String> {
        if self.requested_reviewers.is_empty() {
            None
        } else {
            Some(format!(
                "Requested from {}",
                self.requested_reviewers.join(", ")
            ))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceGap {
    pub repository_id: String,
    pub repository_name: String,
    pub pr_id: String,
    pub number: i64,
    pub title: String,
    pub head_sha: String,
    pub missing_checks: bool,
    pub missing_reviews: bool,
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_attempt_at: Option<DateTime<Utc>>,
}

impl SourceGap {
    pub fn message(&self) -> String {
        let mut missing = Vec::new();
        if self.missing_checks {
            missing.push("checks");
        }
        if self.missing_reviews {
            missing.push("reviews");
        }
        let prior = self
            .last_success_at
            .map(|time| format!("; prior evidence from {}", time.to_rfc3339()))
            .unwrap_or_default();
        format!(
            "#{} in {}: {} unavailable for head {}{}",
            self.number,
            self.repository_name,
            missing.join(" and "),
            self.head_sha.chars().take(8).collect::<String>(),
            prior
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionSnapshot {
    pub rows: Vec<QueueRow>,
    pub repository_freshness: BTreeMap<String, Option<DateTime<Utc>>>,
    pub source_gaps: Vec<SourceGap>,
    /// Human-readable messages mirroring `source_gaps`.
    pub gaps: Vec<String>,
    pub partial: bool,
}

impl AttentionSnapshot {
    pub fn group_rows(&self, group: Group) -> Vec<&QueueRow> {
        self.rows.iter().filter(|row| row.group == group).collect()
    }

    pub fn group_count(&self, group: Group) -> usize {
        self.rows.iter().filter(|row| row.group == group).count()
    }

    pub fn group_counts(&self) -> BTreeMap<Group, usize> {
        let mut counts = BTreeMap::new();
        for group in Group::ALL {
            let count = self.group_count(group);
            if count > 0 {
                counts.insert(group, count);
            }
        }
        counts
    }

    pub fn total(&self) -> usize {
        self.rows.len()
    }
}

/// Reasons applicable to a pull request at `now`, in priority order. Unknown
/// check or review observations cannot contribute CI or review reasons.
pub fn classify_pr(pr: &PullRequest, observation: Observation, now: DateTime<Utc>) -> Vec<Reason> {
    if pr.state != "open" || pr.merged {
        return Vec::new();
    }
    let mut reasons = Vec::new();
    if observation.checks_known && pr.check_state == CheckState::Failure {
        reasons.push(Reason::CheckFailure);
    }
    if pr.mergeable == MergeableState::Conflicting {
        reasons.push(Reason::Conflict);
    }
    if pr.mergeable == MergeableState::Blocked {
        reasons.push(Reason::BlockedMerge);
    }
    if observation.reviews_known && pr.review_state == ReviewState::ChangesRequested {
        reasons.push(Reason::ChangesRequested);
    }
    if observation.reviews_known
        && !pr.draft
        && matches!(pr.review_state, ReviewState::Pending | ReviewState::None)
    {
        reasons.push(Reason::ReviewPending);
    }
    if !pr.draft && now.signed_duration_since(pr.updated_at) >= Duration::days(STALE_AFTER_DAYS) {
        reasons.push(Reason::Stale);
    }
    // A draft only qualifies for a concrete blocker; it never enters awaiting
    // review or stale solely because it is old or awaiting checks.
    if pr.draft {
        reasons.retain(|reason| reason.is_concrete_blocker());
    }
    reasons
}

/// Reasons applicable to an open issue. Only unassigned issues qualify.
pub fn classify_issue(issue: &Issue) -> Vec<Reason> {
    if issue.state != "open" {
        return Vec::new();
    }
    if issue.assignees.is_empty() {
        vec![Reason::Unassigned]
    } else {
        Vec::new()
    }
}

#[derive(Debug, Default)]
pub(crate) struct AttentionInputs {
    pub repositories: Vec<Repository>,
    pub pull_requests: Vec<PullRequest>,
    pub issues: Vec<Issue>,
    pub observations: HashMap<String, Observation>,
    pub observation_records: HashMap<String, Vec<PrObservation>>,
    pub sync_times: HashMap<String, Option<DateTime<Utc>>>,
}

/// Read a consistent local snapshot using keyset pages ordered by ID. This
/// never applies the dashboard's 500-row window or a UI page filter.
async fn read_inputs(store: &Store, repository_id: Option<&str>) -> Result<AttentionInputs> {
    const PAGE_SIZE: usize = 250;
    let mut tx = store.pool().begin().await?;
    let repository_rows =
        sqlx::query("SELECT * FROM repositories WHERE (? IS NULL OR id = ?) ORDER BY id ASC")
            .bind(repository_id)
            .bind(repository_id)
            .fetch_all(&mut *tx)
            .await?;
    let repositories: Vec<Repository> = repository_rows
        .into_iter()
        .map(crate::store::repo_from_row)
        .collect();

    let sync_rows = sqlx::query(
        "SELECT id, last_synced_at FROM repositories WHERE (? IS NULL OR id = ?) ORDER BY id ASC",
    )
    .bind(repository_id)
    .bind(repository_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut sync_times = HashMap::new();
    for row in sync_rows {
        use sqlx::Row;
        let id: String = row.get("id");
        let synced: Option<String> = row
            .try_get::<Option<String>, _>("last_synced_at")
            .ok()
            .flatten();
        sync_times.insert(
            id,
            synced.map(|value| {
                DateTime::parse_from_rfc3339(&value)
                    .map(|time| time.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now())
            }),
        );
    }

    let mut pull_requests = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let rows = sqlx::query(
            "SELECT * FROM pull_requests
             WHERE state = 'open'
               AND (? IS NULL OR repository_id = ?)
               AND (? IS NULL OR id > ?)
             ORDER BY id ASC LIMIT ?",
        )
        .bind(repository_id)
        .bind(repository_id)
        .bind(&cursor)
        .bind(&cursor)
        .bind(PAGE_SIZE as i64)
        .fetch_all(&mut *tx)
        .await?;
        let fetched = rows.len();
        for row in rows {
            let pr = crate::store::pr_from_row(row);
            cursor = Some(pr.id.clone());
            pull_requests.push(pr);
        }
        if fetched < PAGE_SIZE {
            break;
        }
    }

    let mut issues = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let rows = sqlx::query(
            "SELECT * FROM issues
             WHERE state = 'open'
               AND (? IS NULL OR repository_id = ?)
               AND (? IS NULL OR id > ?)
             ORDER BY id ASC LIMIT ?",
        )
        .bind(repository_id)
        .bind(repository_id)
        .bind(&cursor)
        .bind(&cursor)
        .bind(PAGE_SIZE as i64)
        .fetch_all(&mut *tx)
        .await?;
        let fetched = rows.len();
        for row in rows {
            let issue = crate::store::issue_from_row(row);
            cursor = Some(issue.id.clone());
            issues.push(issue);
        }
        if fetched < PAGE_SIZE {
            break;
        }
    }

    let observation_rows = sqlx::query(
        "SELECT * FROM pr_observations WHERE (? IS NULL OR repository_id = ?)
         ORDER BY pr_id ASC, last_attempt_at DESC, source ASC",
    )
    .bind(repository_id)
    .bind(repository_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut observation_records: HashMap<String, Vec<PrObservation>> = HashMap::new();
    for row in observation_rows {
        let record = crate::store::observation_from_row(row);
        observation_records
            .entry(record.pr_id.clone())
            .or_default()
            .push(record);
    }
    let mut observations = HashMap::new();
    for pr in &pull_requests {
        let records = observation_records
            .get(&pr.id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        observations.insert(
            pr.id.clone(),
            crate::store::observation_from_records(&pr.head_sha, &pr.origin, records),
        );
    }
    tx.commit().await?;
    Ok(AttentionInputs {
        repositories,
        pull_requests,
        issues,
        observations,
        observation_records,
        sync_times,
    })
}

pub(crate) async fn build_snapshot(
    store: &Store,
    repository_id: Option<&str>,
    now: DateTime<Utc>,
) -> Result<AttentionSnapshot> {
    let inputs = read_inputs(store, repository_id).await?;
    let repository_names: HashMap<&str, &str> = inputs
        .repositories
        .iter()
        .map(|repo| (repo.id.as_str(), repo.full_name.as_str()))
        .collect();
    let mut rows = Vec::new();
    for pr in &inputs.pull_requests {
        let observation = inputs.observations.get(&pr.id).copied().unwrap_or_default();
        let reasons = classify_pr(pr, observation, now);
        if reasons.is_empty() {
            continue;
        }
        let group = Group::from_reason(reasons[0]);
        let repository_name = repository_names
            .get(pr.repository_id.as_str())
            .copied()
            .unwrap_or(pr.repository_name.as_str())
            .to_string();
        rows.push(QueueRow {
            key: WorkKey::pr(&pr.repository_id, &pr.id),
            group,
            reasons,
            title: pr.title.clone(),
            number: pr.number,
            author: pr.author.clone(),
            updated_at: pr.updated_at,
            origin: pr.origin.clone(),
            repository_name,
            draft: pr.draft,
            requested_reviewers: pr.requested_reviewers.clone(),
            assignees: pr.assignees.clone(),
            milestone: pr.milestone.clone(),
            body: pr.body.clone(),
            observation,
            html_url: pr.html_url.clone(),
        });
    }
    for issue in &inputs.issues {
        let reasons = classify_issue(issue);
        if reasons.is_empty() {
            continue;
        }
        let group = Group::from_reason(reasons[0]);
        let repository_name = repository_names
            .get(issue.repository_id.as_str())
            .copied()
            .unwrap_or(issue.repository_name.as_str())
            .to_string();
        rows.push(QueueRow {
            key: WorkKey::issue(&issue.repository_id, &issue.id),
            group,
            reasons,
            title: issue.title.clone(),
            number: issue.number,
            author: issue.author.clone(),
            updated_at: issue.updated_at,
            origin: issue.origin.clone(),
            repository_name,
            draft: false,
            requested_reviewers: Vec::new(),
            assignees: issue.assignees.clone(),
            milestone: issue.milestone.clone(),
            body: issue.body.clone(),
            observation: Observation::verified(),
            html_url: issue.html_url.clone(),
        });
    }
    rows.sort_by(|left, right| {
        left.group
            .cmp(&right.group)
            .then_with(|| right.updated_at.cmp(&left.updated_at))
            .then_with(|| left.key.cmp(&right.key))
    });

    let mut repository_freshness = BTreeMap::new();
    for repo in &inputs.repositories {
        repository_freshness.insert(
            repo.id.clone(),
            inputs.sync_times.get(&repo.id).cloned().flatten(),
        );
    }

    // Source gaps are reported for every scoped open live PR whose current
    // head lacks verified check or review observations. Prior evidence stays
    // dated and separate from current counts.
    let mut source_gaps = Vec::new();
    for pr in &inputs.pull_requests {
        if pr.origin != DataOrigin::GitHub {
            continue;
        }
        let observation = inputs.observations.get(&pr.id).copied().unwrap_or_default();
        if observation.is_complete() {
            continue;
        }
        let records = inputs
            .observation_records
            .get(&pr.id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let current: Vec<&PrObservation> = records
            .iter()
            .filter(|record| record.head_sha == pr.head_sha)
            .collect();
        let last_success_at = current
            .iter()
            .filter_map(|record| record.last_success_at)
            .max();
        let last_attempt_at = current.iter().map(|record| record.last_attempt_at).max();
        let repository_name = repository_names
            .get(pr.repository_id.as_str())
            .copied()
            .unwrap_or(pr.repository_name.as_str())
            .to_string();
        source_gaps.push(SourceGap {
            repository_id: pr.repository_id.clone(),
            repository_name,
            pr_id: pr.id.clone(),
            number: pr.number,
            title: pr.title.clone(),
            head_sha: pr.head_sha.clone(),
            missing_checks: !observation.checks_known,
            missing_reviews: !observation.reviews_known,
            last_success_at,
            last_attempt_at,
        });
    }
    let gaps = source_gaps.iter().map(SourceGap::message).collect();
    let partial = !source_gaps.is_empty() || repository_freshness.values().any(Option::is_none);
    Ok(AttentionSnapshot {
        rows,
        repository_freshness,
        source_gaps,
        gaps,
        partial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::{CredentialStore, MemoryStore};
    use crate::service::AppService;
    use std::sync::Arc;
    use tempfile::TempDir;

    async fn demo_service(temp: &TempDir) -> AppService {
        let creds = Arc::new(MemoryStore::new()) as Arc<dyn CredentialStore>;
        AppService::open(temp.path().to_path_buf(), creds, true)
            .await
            .expect("service should initialize")
    }

    fn pr_fixture(number: i64, updated_at: DateTime<Utc>) -> PullRequest {
        PullRequest {
            id: format!("gh-pr-test-{number}"),
            repository_id: "repo-x".into(),
            repository_name: "acme/x".into(),
            number,
            title: format!("PR {number}"),
            body: String::new(),
            author: "maya".into(),
            state: "open".into(),
            draft: false,
            merged: false,
            mergeable: MergeableState::Mergeable,
            created_at: updated_at - Duration::days(30),
            updated_at,
            merged_at: None,
            base_ref: "main".into(),
            head_ref: "feature".into(),
            base_sha: "base".into(),
            head_sha: "head".into(),
            additions: 1,
            deletions: 1,
            changed_files: 1,
            commit_count: 1,
            review_state: ReviewState::Approved,
            check_state: CheckState::Success,
            labels: vec![],
            assignees: vec![],
            requested_reviewers: vec![],
            milestone: None,
            html_url: format!("https://github.com/acme/x/pull/{number}"),
            risk_score: 0,
            synced_at: updated_at,
            origin: DataOrigin::GitHub,
        }
    }

    fn fixed_now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-24T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[tokio::test]
    async fn attention_seeded_profile_has_four_unique_items_and_reasons() {
        let temp = TempDir::new().unwrap();
        let service = demo_service(&temp).await;
        let now = Utc::now();
        let snapshot = service.attention(None, now).await.unwrap();
        assert_eq!(snapshot.rows.len(), 4, "rows: {:?}", snapshot.rows);
        let keys: Vec<(i64, Group)> = snapshot
            .rows
            .iter()
            .map(|row| (row.number, row.group))
            .collect();
        assert!(keys.contains(&(412, Group::Blocked)));
        assert!(keys.contains(&(176, Group::Blocked)));
        assert!(keys.contains(&(288, Group::AwaitingReview)));
        assert!(keys.contains(&(651, Group::Unassigned)));
        assert_eq!(snapshot.group_count(Group::Blocked), 2);
        assert_eq!(snapshot.group_count(Group::AwaitingReview), 1);
        assert_eq!(snapshot.group_count(Group::Unassigned), 1);
        assert_eq!(snapshot.group_count(Group::Stale), 0);

        let row_412 = snapshot.rows.iter().find(|row| row.number == 412).unwrap();
        assert_eq!(row_412.reasons.len(), 2);
        assert!(row_412.reasons.contains(&Reason::CheckFailure));
        assert!(row_412.reasons.contains(&Reason::ChangesRequested));
        let row_176 = snapshot.rows.iter().find(|row| row.number == 176).unwrap();
        assert!(row_176.reasons.contains(&Reason::Conflict));
        assert!(row_176.reasons.contains(&Reason::CheckFailure));
        assert!(row_176.reasons.contains(&Reason::ReviewPending));
        assert_eq!(row_176.requested_reviewers, vec!["devin".to_string()]);
        let row_288 = snapshot.rows.iter().find(|row| row.number == 288).unwrap();
        assert_eq!(row_288.requested_reviewers, vec!["maya".to_string()]);
        assert!(
            row_288
                .review_request_label()
                .as_deref()
                .unwrap()
                .contains("maya")
        );
        assert!(!snapshot.rows.iter().any(|row| row.number == 291));
        assert!(!snapshot.rows.iter().any(|row| row.number == 604));
    }

    #[tokio::test]
    async fn attention_scoped_web_console_returns_288_and_651_only() {
        let temp = TempDir::new().unwrap();
        let service = demo_service(&temp).await;
        let snapshot = service
            .attention(Some("repo-0002"), Utc::now())
            .await
            .unwrap();
        let mut numbers: Vec<i64> = snapshot.rows.iter().map(|row| row.number).collect();
        numbers.sort();
        assert_eq!(numbers, vec![288, 651]);
        assert_eq!(snapshot.repository_freshness.len(), 1);
        assert!(snapshot.repository_freshness.contains_key("repo-0002"));
    }

    #[tokio::test]
    async fn attention_unknown_observations_cannot_contribute_review_or_ci_reasons() {
        let now = fixed_now();
        let mut pr = pr_fixture(1, now - Duration::hours(1));
        pr.check_state = CheckState::Failure;
        pr.review_state = ReviewState::ChangesRequested;
        let unknown = Observation::default();
        assert!(classify_pr(&pr, unknown, now).is_empty());
        // An independently observed conflict still qualifies.
        pr.mergeable = MergeableState::Conflicting;
        let reasons = classify_pr(&pr, unknown, now);
        assert_eq!(reasons, vec![Reason::Conflict]);
        // Verified observations add the other reasons.
        let reasons = classify_pr(&pr, Observation::verified(), now);
        assert_eq!(
            reasons,
            vec![
                Reason::CheckFailure,
                Reason::Conflict,
                Reason::ChangesRequested
            ]
        );
    }

    #[test]
    fn attention_stale_boundary_is_exact_fourteen_days_in_utc() {
        let now = fixed_now();
        let approved_clean = pr_fixture(1, now - Duration::days(14) + Duration::hours(1));
        assert!(classify_pr(&approved_clean, Observation::verified(), now).is_empty());
        let exactly = pr_fixture(2, now - Duration::days(14));
        assert_eq!(
            classify_pr(&exactly, Observation::verified(), now),
            vec![Reason::Stale]
        );
        let later = pr_fixture(3, now - Duration::days(20));
        assert_eq!(
            classify_pr(&later, Observation::verified(), now),
            vec![Reason::Stale]
        );
    }

    #[test]
    fn attention_drafts_require_a_concrete_blocker_and_closed_work_is_excluded() {
        let now = fixed_now();
        let mut draft = pr_fixture(1, now - Duration::hours(1));
        draft.draft = true;
        draft.review_state = ReviewState::Pending;
        draft.check_state = CheckState::Failure;
        assert_eq!(
            classify_pr(&draft, Observation::verified(), now),
            vec![Reason::CheckFailure]
        );
        draft.mergeable = MergeableState::Mergeable;
        draft.check_state = CheckState::Success;
        assert!(classify_pr(&draft, Observation::verified(), now).is_empty());
        let mut closed = pr_fixture(2, now - Duration::days(30));
        closed.state = "closed".into();
        closed.check_state = CheckState::Failure;
        assert!(classify_pr(&closed, Observation::verified(), now).is_empty());
        let mut merged = pr_fixture(3, now - Duration::days(30));
        merged.merged = true;
        assert!(classify_pr(&merged, Observation::verified(), now).is_empty());
    }

    #[test]
    fn attention_issue_classification_only_open_unassigned() {
        let issue = Issue {
            id: "issue-651".into(),
            repository_id: "repo-0002".into(),
            repository_name: "acme/web-console".into(),
            number: 651,
            title: "Unassigned".into(),
            body: String::new(),
            author: "maya".into(),
            state: "open".into(),
            created_at: fixed_now(),
            updated_at: fixed_now(),
            closed_at: None,
            labels: vec![],
            assignees: vec![],
            milestone: None,
            comments: 0,
            html_url: String::new(),
            origin: DataOrigin::GitHub,
        };
        assert_eq!(classify_issue(&issue), vec![Reason::Unassigned]);
        let mut assigned = issue.clone();
        assigned.assignees = vec!["maya".into()];
        assert!(classify_issue(&assigned).is_empty());
        let mut closed = issue.clone();
        closed.state = "closed".into();
        assert!(classify_issue(&closed).is_empty());
    }

    #[tokio::test]
    async fn attention_duplicate_numbers_across_repos_and_501st_pr_are_retained() {
        let temp = TempDir::new().unwrap();
        let service = demo_service(&temp).await;
        let account = service.store.accounts().await.unwrap().remove(0);
        for (index, repo_name) in ["bulk-a", "bulk-b"].iter().enumerate() {
            let repo = Repository {
                id: format!("bulk-repo-{index}"),
                account_id: account.id.clone(),
                owner: "acme".into(),
                name: (*repo_name).into(),
                full_name: format!("acme/{repo_name}"),
                description: None,
                default_branch: "main".into(),
                private: false,
                archived: false,
                stars: 0,
                open_issues: 0,
                html_url: format!("https://github.com/acme/{repo_name}"),
                language: None,
                pushed_at: Some(Utc::now()),
                updated_at: Utc::now(),
                favorite: false,
                workspace: None,
                origin: DataOrigin::GitHub,
            };
            service.store.upsert_repository(&repo).await.unwrap();
        }
        // Duplicate PR number in two repositories must produce two keys.
        for repo_id in ["bulk-repo-0", "bulk-repo-1"] {
            let mut pr = pr_fixture(77, Utc::now() - Duration::hours(2));
            pr.id = format!("gh-pr-{repo_id}-77");
            pr.repository_id = repo_id.into();
            pr.repository_name = format!("acme/{repo_id}");
            pr.check_state = CheckState::Failure;
            pr.origin = DataOrigin::Demo;
            service.store.upsert_pull_request(&pr).await.unwrap();
        }
        // Insert 501 additional blocked PRs; none may be silently dropped by a
        // dashboard-style 500-row cap.
        for number in 1000..1501 {
            let mut pr = pr_fixture(number, Utc::now() - Duration::hours(2));
            pr.id = format!("gh-pr-bulk-{number}");
            pr.repository_id = "bulk-repo-0".into();
            pr.repository_name = "acme/bulk-a".into();
            pr.check_state = CheckState::Failure;
            pr.origin = DataOrigin::Demo;
            service.store.upsert_pull_request(&pr).await.unwrap();
        }
        let snapshot = service
            .attention(Some("bulk-repo-0"), Utc::now())
            .await
            .unwrap();
        assert_eq!(
            snapshot.rows.iter().filter(|row| row.number == 77).count(),
            1
        );
        assert_eq!(snapshot.rows.len(), 502);
        let all = service.attention(None, Utc::now()).await.unwrap();
        assert_eq!(
            all.rows
                .iter()
                .filter(|row| row.number == 77)
                .map(|row| row.key.repository_id.clone())
                .collect::<Vec<_>>()
                .len(),
            2
        );
    }
}
