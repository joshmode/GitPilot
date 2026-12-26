//! Read-only Projects planning surface helpers. Board and list operate over
//! the same cached items and never infer assignees, checks or progress that
//! was not returned by GitHub.

use gitpilot_core::{DataOrigin, GitHubProject, GitHubProjectItem, Issue, PullRequest, Repository};

pub const UNKNOWN_LANE: &str = "Unknown";
pub const PROJECT_ITEM_SNAPSHOT_LIMIT: usize = 100;

/// Group cached item indices into lanes: exact nonempty labels are preserved,
/// blank/unknown values land in an explicit `Unknown` lane, first-seen lane
/// order is stable, and `Unknown` is always last.
#[allow(dead_code)]
pub fn lanes(project: &GitHubProject) -> Vec<(String, Vec<usize>)> {
    lanes_for_indices(project, &(0..project.items.len()).collect::<Vec<_>>())
}

fn lane_name(state: &str) -> String {
    let trimmed = state.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        UNKNOWN_LANE.to_string()
    } else {
        state.to_string()
    }
}

fn lanes_for_indices(project: &GitHubProject, indices: &[usize]) -> Vec<(String, Vec<usize>)> {
    let mut ordered: Vec<(String, Vec<usize>)> = Vec::new();
    let mut unknown: Vec<usize> = Vec::new();
    for &index in indices {
        let Some(item) = project.items.get(index) else {
            continue;
        };
        let label = lane_name(&item.state);
        if label == UNKNOWN_LANE {
            unknown.push(index);
            continue;
        }
        if let Some((_, members)) = ordered.iter_mut().find(|(name, _)| name == &label) {
            members.push(index);
        } else {
            ordered.push((label, vec![index]));
        }
    }
    if !unknown.is_empty() {
        ordered.push((UNKNOWN_LANE.to_string(), unknown));
    }
    ordered
}

/// Board-local repository filter: matches the project's owning account and the
/// repository full name before grouping. Drafts without a repository appear
/// only when no repo filter is active.
pub fn filtered_indices(
    project: &GitHubProject,
    repositories: &[Repository],
    repo_filter: Option<&str>,
) -> Vec<usize> {
    match repo_filter {
        None => (0..project.items.len()).collect(),
        Some(full_name) => {
            let allowed: Vec<&Repository> = repositories
                .iter()
                .filter(|repo| {
                    repo.account_id == project.account_id
                        && repo.full_name.eq_ignore_ascii_case(full_name)
                })
                .collect();
            project
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| {
                    item.repository_name.as_deref().is_some_and(|name| {
                        allowed
                            .iter()
                            .any(|repo| repo.full_name.eq_ignore_ascii_case(name))
                    })
                })
                .map(|(index, _)| index)
                .collect()
        }
    }
}

pub fn lanes_filtered(
    project: &GitHubProject,
    repositories: &[Repository],
    repo_filter: Option<&str>,
) -> Vec<(String, Vec<usize>)> {
    let indices = filtered_indices(project, repositories, repo_filter);
    lanes_for_indices(project, &indices)
}

/// Repositories available for the board-local filter, scoped to the project's
/// owning account.
pub fn filterable_repositories<'a>(
    project: &GitHubProject,
    repositories: &'a [Repository],
) -> Vec<&'a Repository> {
    let mut rows: Vec<&Repository> = repositories
        .iter()
        .filter(|repo| repo.account_id == project.account_id)
        .collect();
    rows.sort_by(|left, right| left.full_name.cmp(&right.full_name));
    rows
}

/// Select by account and project ID. Closed projects remain selectable.
pub fn select_project<'a>(
    projects: &'a [GitHubProject],
    project_id: Option<&str>,
) -> Option<&'a GitHubProject> {
    if let Some(id) = project_id
        && let Some(project) = projects.iter().find(|project| project.id == id)
    {
        return Some(project);
    }
    default_project(projects)
}

/// Default to the most recently synced open project across the account scope;
/// fall back to the most recently synced closed project.
pub fn default_project(projects: &[GitHubProject]) -> Option<&GitHubProject> {
    projects
        .iter()
        .filter(|project| !project.closed)
        .max_by(|left, right| {
            left.synced_at
                .cmp(&right.synced_at)
                .then_with(|| left.id.cmp(&right.id))
        })
        .or_else(|| {
            projects.iter().max_by(|left, right| {
                left.synced_at
                    .cmp(&right.synced_at)
                    .then_with(|| left.id.cmp(&right.id))
            })
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CachedMatch {
    PullRequest(IdMatch),
    Issue(IdMatch),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdMatch {
    pub key: gitpilot_core::WorkKey,
    pub number: i64,
    pub title: String,
    pub html_url: String,
}

/// Map a project item to a cached PR or issue only when account, repository,
/// kind and canonical URL (or compatible repo+number URL/id) all agree.
pub fn match_cached_item(
    project: &GitHubProject,
    item: &GitHubProjectItem,
    repositories: &[Repository],
    pull_requests: &[PullRequest],
    issues: &[Issue],
) -> Option<CachedMatch> {
    let repo = repositories.iter().find(|repo| {
        repo.account_id == project.account_id
            && item
                .repository_name
                .as_deref()
                .is_some_and(|name| repo.full_name.eq_ignore_ascii_case(name))
    })?;
    match item.content_type.as_str() {
        "PullRequest" => {
            let pr = pull_requests
                .iter()
                .find(|pr| pr.repository_id == repo.id && project_item_matches_pr(item, pr))?;
            Some(CachedMatch::PullRequest(IdMatch {
                key: gitpilot_core::WorkKey::pr(&pr.repository_id, &pr.id),
                number: pr.number,
                title: pr.title.clone(),
                html_url: pr.html_url.clone(),
            }))
        }
        "Issue" => {
            let issue = issues.iter().find(|issue| {
                issue.repository_id == repo.id && project_item_matches_issue(item, issue)
            })?;
            Some(CachedMatch::Issue(IdMatch {
                key: gitpilot_core::WorkKey::issue(&issue.repository_id, &issue.id),
                number: issue.number,
                title: issue.title.clone(),
                html_url: issue.html_url.clone(),
            }))
        }
        _ => None,
    }
}

fn canonical_url_matches(item: &GitHubProjectItem, cached_url: &str) -> bool {
    item.url
        .as_deref()
        .is_some_and(|url| !url.is_empty() && url == cached_url)
}

fn url_number(url: &str, kind: &str) -> Option<i64> {
    let marker = format!("/{kind}/");
    let (_, tail) = url.split_once(&marker)?;
    tail.split(['/', '?', '#'])
        .next()
        .and_then(|value| value.parse::<i64>().ok())
}

fn project_item_matches_pr(item: &GitHubProjectItem, pr: &PullRequest) -> bool {
    if canonical_url_matches(item, &pr.html_url) {
        return true;
    }
    // Compatible identity: same repository (checked by caller), kind and PR
    // number parsed from the canonical GitHub URL, or matching content ID.
    if let Some(url) = item.url.as_deref()
        && url_number(url, "pull") == Some(pr.number)
    {
        return true;
    }
    item.content_id
        .as_deref()
        .is_some_and(|content_id| content_id == pr.id)
}

fn project_item_matches_issue(item: &GitHubProjectItem, issue: &Issue) -> bool {
    if canonical_url_matches(item, &issue.html_url) {
        return true;
    }
    if let Some(url) = item.url.as_deref()
        && url_number(url, "issues") == Some(issue.number)
    {
        return true;
    }
    item.content_id
        .as_deref()
        .is_some_and(|content_id| content_id == issue.id)
}

/// Milestone ratios are kept strictly separate from board status. Missing
/// milestone snapshots are `Unavailable`; a known zero denominator is
/// `NoIssues`; only a known positive total produces a ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MilestoneProgress {
    Unavailable,
    NoIssues,
    Ratio(f32),
}

pub fn milestone_progress(
    milestone: Option<&gitpilot_core::MilestoneSnapshot>,
) -> MilestoneProgress {
    match milestone {
        None => MilestoneProgress::Unavailable,
        Some(milestone) => {
            let total = milestone.open_issues + milestone.closed_issues;
            if total <= 0 {
                MilestoneProgress::NoIssues
            } else {
                MilestoneProgress::Ratio(milestone.closed_issues as f32 / total as f32)
            }
        }
    }
}

pub fn account_label(project: &GitHubProject) -> String {
    format!(
        "{} / {} #{}",
        project.owner_login, project.title, project.number
    )
}

#[allow(dead_code)]
pub fn origin_label(project: &GitHubProject, repositories: &[Repository]) -> &'static str {
    let has_demo = repositories
        .iter()
        .any(|repo| repo.account_id == project.account_id && repo.origin == DataOrigin::Demo);
    if has_demo { "Demo data" } else { "Live GitHub" }
}

#[cfg(test)]
mod project_ui_tests {
    use super::*;
    use chrono::{Duration, Utc};

    fn project_with(items: Vec<(&str, &str)>) -> GitHubProject {
        let now = Utc::now();
        GitHubProject {
            id: "PVT_1".into(),
            account_id: "acct-1".into(),
            owner_login: "acme".into(),
            number: 12,
            title: "Platform reliability".into(),
            description: String::new(),
            url: "https://github.com/orgs/acme/projects/12".into(),
            closed: false,
            synced_at: now,
            items: items
                .into_iter()
                .enumerate()
                .map(|(index, (state, repo))| GitHubProjectItem {
                    id: format!("PVTI_{index}"),
                    content_type: "Issue".into(),
                    content_id: Some(format!("I_{index}")),
                    title: format!("Item {index}"),
                    state: state.into(),
                    url: Some(format!("https://github.com/acme/app/issues/{}", index + 1)),
                    repository_name: (!repo.is_empty()).then(|| repo.to_string()),
                    updated_at: Some(now - Duration::hours(index as i64)),
                })
                .collect(),
        }
    }

    #[test]
    fn project_ui_zero_items_produces_no_lanes_and_no_inferred_progress() {
        let project = project_with(vec![]);
        assert!(lanes(&project).is_empty());
        assert_eq!(project.items.len(), 0);
        assert_eq!(milestone_progress(None), MilestoneProgress::Unavailable);
    }

    #[test]
    fn project_ui_mixed_case_custom_states_preserve_exact_labels_and_unknown_last() {
        let project = project_with(vec![
            ("In Progress", "acme/app"),
            ("", "acme/app"),
            ("In Progress", "acme/app"),
            ("unknown", "acme/app"),
            ("Done", "acme/app"),
            ("Blocked", "acme/app"),
            ("done", "acme/app"),
        ]);
        let lanes = lanes(&project);
        let names: Vec<&str> = lanes.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            vec!["In Progress", "Done", "Blocked", "done", "Unknown"]
        );
        assert_eq!(names.last(), Some(&"Unknown"));
        // Every cached item appears exactly once.
        let mut seen: Vec<usize> = lanes
            .iter()
            .flat_map(|(_, members)| members.iter().copied())
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5, 6]);
        // Mixed-case labels stay distinct; first-seen order stable.
        assert_eq!(lanes[0].1, vec![0, 2]);
        assert_eq!(lanes[1].1, vec![4]);
        assert_eq!(lanes[2].1, vec![5]);
        assert_eq!(lanes[3].1, vec![6]);
        assert_eq!(lanes[4].1, vec![1, 3]);
    }

    #[test]
    fn project_ui_nine_and_hundred_cached_items_appear_once_each() {
        let nine = project_with((0..9).map(|_| ("Todo", "acme/app")).collect());
        let lanes9 = lanes(&nine);
        assert_eq!(lanes9.len(), 1);
        assert_eq!(lanes9[0].1.len(), 9);
        let hundred = project_with(
            (0..100)
                .map(|i| (if i % 2 == 0 { "Todo" } else { "Done" }, "acme/app"))
                .collect(),
        );
        let lanes100 = lanes(&hundred);
        let mut ids: Vec<usize> = lanes100
            .iter()
            .flat_map(|(_, members)| members.iter().copied())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..100).collect::<Vec<_>>());
        assert_eq!(lanes100.iter().map(|(_, m)| m.len()).sum::<usize>(), 100);
    }

    #[test]
    fn project_ui_draft_without_url_or_repo_only_in_all_filter() {
        let mut project = project_with(vec![("Todo", "acme/app")]);
        project.items.push(GitHubProjectItem {
            id: "PVTI_draft".into(),
            content_type: "DraftIssue".into(),
            content_id: None,
            title: "Draft idea".into(),
            state: "Todo".into(),
            url: None,
            repository_name: None,
            updated_at: None,
        });
        let now = Utc::now();
        let repos = vec![Repository {
            id: "repo-1".into(),
            account_id: "acct-1".into(),
            owner: "acme".into(),
            name: "app".into(),
            full_name: "acme/app".into(),
            description: None,
            default_branch: "main".into(),
            private: false,
            archived: false,
            stars: 0,
            open_issues: 0,
            html_url: "https://github.com/acme/app".into(),
            language: None,
            pushed_at: None,
            updated_at: now,
            favorite: false,
            workspace: None,
            origin: DataOrigin::GitHub,
        }];
        let all = filtered_indices(&project, &repos, None);
        assert_eq!(all, vec![0, 1]);
        let filtered = filtered_indices(&project, &repos, Some("acme/app"));
        assert_eq!(filtered, vec![0]);
        let draft = &project.items[1];
        assert!(draft.url.is_none());
        assert!(match_cached_item(&project, draft, &repos, &[], &[]).is_none());
        assert!(
            lanes_filtered(&project, &repos, Some("acme/app"))
                .iter()
                .all(|(_, members)| members.iter().all(|index| *index != 1))
        );
    }

    #[test]
    fn project_ui_two_owners_with_project_12_select_by_account_and_id() {
        let now = Utc::now();
        let mut first = project_with(vec![("Todo", "acme/app")]);
        first.id = "PVT_acme".into();
        first.account_id = "acct-acme".into();
        first.owner_login = "acme".into();
        first.number = 12;
        first.synced_at = now - Duration::hours(2);
        let mut second = project_with(vec![("Done", "other/app")]);
        second.id = "PVT_other".into();
        second.account_id = "acct-other".into();
        second.owner_login = "other".into();
        second.number = 12;
        second.synced_at = now - Duration::hours(1);
        let projects = vec![first, second];
        // Default is the most recently synced open project.
        assert_eq!(select_project(&projects, None).unwrap().id, "PVT_other");
        // Selection by ID distinguishes equal project numbers across owners.
        assert_eq!(
            select_project(&projects, Some("PVT_acme")).unwrap().id,
            "PVT_acme"
        );
        assert_eq!(
            select_project(&projects, Some("PVT_other"))
                .unwrap()
                .owner_login,
            "other"
        );
        // Closed projects remain selectable.
        let mut closed = projects.clone();
        closed[0].closed = true;
        assert_eq!(
            select_project(&closed, Some("PVT_acme")).unwrap().id,
            "PVT_acme"
        );
    }

    #[test]
    fn project_ui_repeated_item_numbers_in_different_repos_do_not_cross_match() {
        let project = project_with(vec![("Todo", "acme/one"), ("Todo", "acme/two")]);
        let now = Utc::now();
        let repo_one = Repository {
            id: "repo-one".into(),
            account_id: "acct-1".into(),
            owner: "acme".into(),
            name: "one".into(),
            full_name: "acme/one".into(),
            description: None,
            default_branch: "main".into(),
            private: false,
            archived: false,
            stars: 0,
            open_issues: 0,
            html_url: "https://github.com/acme/one".into(),
            language: None,
            pushed_at: None,
            updated_at: now,
            favorite: false,
            workspace: None,
            origin: DataOrigin::GitHub,
        };
        let repo_two = Repository {
            id: "repo-two".into(),
            full_name: "acme/two".into(),
            name: "two".into(),
            html_url: "https://github.com/acme/two".into(),
            ..repo_one.clone()
        };
        let repos = vec![repo_one, repo_two];
        // Both project items point at issue #1 in their respective repos.
        let mut items = project.items.clone();
        items[0].url = Some("https://github.com/acme/one/issues/1".into());
        items[1].url = Some("https://github.com/acme/two/issues/1".into());
        let mut project = project.clone();
        project.items = items;
        let issue_one = Issue {
            id: "issue-one".into(),
            repository_id: "repo-one".into(),
            repository_name: "acme/one".into(),
            number: 1,
            title: "Issue in one".into(),
            body: String::new(),
            author: "maya".into(),
            state: "open".into(),
            created_at: now,
            updated_at: now,
            closed_at: None,
            labels: vec![],
            assignees: vec![],
            milestone: None,
            comments: 0,
            html_url: "https://github.com/acme/one/issues/1".into(),
            origin: DataOrigin::GitHub,
        };
        let issue_two = Issue {
            id: "issue-two".into(),
            repository_id: "repo-two".into(),
            repository_name: "acme/two".into(),
            number: 1,
            title: "Issue in two".into(),
            html_url: "https://github.com/acme/two/issues/1".into(),
            ..issue_one.clone()
        };
        let issues = vec![issue_one, issue_two];
        assert_eq!(
            match_cached_item(&project, &project.items[0], &repos, &[], &issues),
            Some(CachedMatch::Issue(IdMatch {
                key: gitpilot_core::WorkKey::issue("repo-one", "issue-one"),
                number: 1,
                title: "Issue in one".into(),
                html_url: "https://github.com/acme/one/issues/1".into(),
            }))
        );
        assert_eq!(
            match_cached_item(&project, &project.items[1], &repos, &[], &issues),
            Some(CachedMatch::Issue(IdMatch {
                key: gitpilot_core::WorkKey::issue("repo-two", "issue-two"),
                number: 1,
                title: "Issue in two".into(),
                html_url: "https://github.com/acme/two/issues/1".into(),
            }))
        );
        // Wrong account must not match even if the repository name matches.
        let mut foreign = project.clone();
        foreign.account_id = "acct-other".into();
        assert!(match_cached_item(&foreign, &foreign.items[0], &repos, &[], &issues).is_none());
    }

    #[test]
    fn project_ui_milestone_progress_distinguishes_missing_empty_and_ratio() {
        assert_eq!(milestone_progress(None), MilestoneProgress::Unavailable);
        let now = Utc::now();
        let zero = gitpilot_core::MilestoneSnapshot {
            id: "m0".into(),
            repository_id: "repo".into(),
            title: "Empty".into(),
            state: "open".into(),
            open_issues: 0,
            closed_issues: 0,
            due_on: None,
            fetched_at: now,
        };
        assert_eq!(milestone_progress(Some(&zero)), MilestoneProgress::NoIssues);
        let positive = gitpilot_core::MilestoneSnapshot {
            open_issues: 1,
            closed_issues: 3,
            ..zero
        };
        match milestone_progress(Some(&positive)) {
            MilestoneProgress::Ratio(ratio) => assert!((ratio - 0.75).abs() < 0.001),
            other => panic!("expected ratio, got {other:?}"),
        }
    }

    #[test]
    fn project_ui_account_filter_and_limited_snapshot_constant() {
        assert_eq!(PROJECT_ITEM_SNAPSHOT_LIMIT, 100);
        let project = project_with(vec![("Todo", "acme/app")]);
        let now = Utc::now();
        let repos = vec![
            Repository {
                id: "mine".into(),
                account_id: "acct-1".into(),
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
                updated_at: now,
                favorite: false,
                workspace: None,
                origin: DataOrigin::GitHub,
            },
            Repository {
                id: "slot".into(),
                account_id: "acct-other".into(),
                full_name: "other/app".into(),
                ..Repository {
                    id: "slot".into(),
                    account_id: "acct-other".into(),
                    owner: "other".into(),
                    name: "app".into(),
                    full_name: "other/app".into(),
                    description: None,
                    default_branch: "main".into(),
                    private: false,
                    archived: false,
                    stars: 0,
                    open_issues: 0,
                    html_url: String::new(),
                    language: None,
                    pushed_at: None,
                    updated_at: now,
                    favorite: false,
                    workspace: None,
                    origin: DataOrigin::GitHub,
                }
            },
        ];
        let available = filterable_repositories(&project, &repos);
        assert_eq!(available.len(), 1);
        assert_eq!(available[0].full_name, "acme/app");
        assert!(filtered_indices(&project, &repos, Some("other/app")).is_empty());
    }
}
