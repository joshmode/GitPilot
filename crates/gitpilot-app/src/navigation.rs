//! Navigation state for the queue inspector and full item view. Opening an
//! item preserves the originating screen, scope, filters, search, page, scroll
//! offset and keyboard focus so Back restores the exact working context.

use crate::nav::Screen;
use crate::state::{DetailTab, Load, QueueTab, UiState};
use gitpilot_core::{AttentionSnapshot, Group, QueueRow, WorkKey};

pub fn open_item(state: &mut UiState, key: WorkKey, tab: DetailTab) {
    if !state.detail_open {
        state.origin_screen = Some(state.screen);
        state.origin_queue_tab = state.queue_tab;
        state.origin_queue_filter = state.queue_filter;
        state.origin_search = match state.screen {
            Screen::Overview => state.queue_search.clone(),
            Screen::Issues => state.issues_search.clone(),
            _ => state.pr_search.clone(),
        };
        state.origin_page = state.pr_page;
        state.saved_scroll_offset = state.list_scroll_offset;
        if state.focus_id.is_none() {
            state.focus_id = state
                .selected_key
                .as_ref()
                .map(work_key_id)
                .or_else(|| Some(work_key_id(&key)));
        }
    }
    state.selected_key = Some(key);
    state.detail_tab = tab;
    state.detail_open = true;
}

pub fn back(state: &mut UiState) {
    state.detail_open = false;
    if let Some(screen) = state.origin_screen.take() {
        state.screen = screen;
    }
    state.queue_tab = state.origin_queue_tab;
    state.queue_filter = state.origin_queue_filter;
    match state.screen {
        Screen::Overview => state.queue_search = state.origin_search.clone(),
        Screen::Issues => state.issues_search = state.origin_search.clone(),
        _ => {
            if !state.origin_search.is_empty() {
                state.pr_search = state.origin_search.clone();
            }
        }
    }
    state.pr_page = state.origin_page;
    state.list_scroll_offset = state.saved_scroll_offset;
    state.restore_focus_id = state.focus_id.clone();
    state.selected_detail = Load::Idle;
    state.recommendations = Load::Idle;
    state.detail_tab = DetailTab::Overview;
    state.highlight_tab = None;
    // Keep the selected key so the queue/inspector can restore selection and
    // move to a neighbour if the item disappeared while detail was open.
}

pub fn work_key_id(key: &WorkKey) -> String {
    format!("{:?}:{}:{}", key.kind, key.repository_id, key.object_id)
}

/// Filter the already-order snapshot by tab, group reason and search term.
/// Counts derive from the returned visible rows so rail totals and group
/// headings can never disagree with what is displayed.
pub fn filter_queue(
    snapshot: &AttentionSnapshot,
    tab: QueueTab,
    filter: Option<Group>,
    search: &str,
) -> Vec<QueueRow> {
    let needle = search.trim().to_ascii_lowercase();
    snapshot
        .rows
        .iter()
        .filter(|row| match tab {
            QueueTab::AllWork => true,
            QueueTab::PullRequests => row.key.kind == gitpilot_core::WorkKind::Pr,
            QueueTab::Issues => row.key.kind == gitpilot_core::WorkKind::Issue,
        })
        .filter(|row| filter.is_none_or(|group| row.group == group))
        .filter(|row| {
            if needle.is_empty() {
                return true;
            }
            row.title.to_ascii_lowercase().contains(&needle)
                || row.repository_name.to_ascii_lowercase().contains(&needle)
                || row.author.to_ascii_lowercase().contains(&needle)
                || format!("#{}", row.number).contains(&needle)
                || row.number.to_string().contains(&needle)
        })
        .cloned()
        .collect()
}

/// Choose the nearest visible row after a selection disappears.
pub fn nearest_visible_key(visible: &[QueueRow], previous: Option<&WorkKey>) -> Option<WorkKey> {
    if visible.is_empty() {
        return None;
    }
    if let Some(previous) = previous
        && visible.iter().any(|row| &row.key == previous)
    {
        return Some(previous.clone());
    }
    if let Some(previous) = previous
        && let Some(row) = visible
            .iter()
            .find(|row| row.group == group_for_previous(visible, previous))
    {
        return Some(row.key.clone());
    }
    visible.first().map(|row| row.key.clone())
}

fn group_for_previous(visible: &[QueueRow], previous: &WorkKey) -> Group {
    // Previous item is gone, so infer from its key kind where possible.
    match previous.kind {
        gitpilot_core::WorkKind::Issue => Group::Unassigned,
        gitpilot_core::WorkKind::Pr => visible
            .first()
            .map(|row| row.group)
            .unwrap_or(Group::Blocked),
    }
}

/// Keep selection on the first visible row in wide layouts without overriding
/// an explicit selection that still exists.
pub fn ensure_visible_selection(
    selected: &mut Option<WorkKey>,
    visible: &[QueueRow],
    wide: bool,
) -> bool {
    let still_visible = selected
        .as_ref()
        .is_some_and(|key| visible.iter().any(|row| &row.key == key));
    if still_visible {
        return false;
    }
    let replacement = nearest_visible_key(visible, selected.as_ref());
    let changed = replacement != *selected;
    if wide || selected.is_none() {
        *selected = replacement;
    } else {
        *selected = None;
    }
    changed
}

/// Move selection through keys in the same order as visible rows.
pub fn move_selection_from_keys(
    visible: &[WorkKey],
    current_index: Option<usize>,
    delta: i32,
) -> Option<WorkKey> {
    if visible.is_empty() {
        return None;
    }
    let index = current_index.unwrap_or(0) as i32;
    let next = (index + delta).rem_euclid(visible.len() as i32) as usize;
    Some(visible[next].clone())
}

/// Move selection through visible rows with arrow keys, returning the new key.
pub fn move_selection(
    visible: &[QueueRow],
    current: Option<&WorkKey>,
    delta: i32,
) -> Option<WorkKey> {
    if visible.is_empty() {
        return None;
    }
    let index = current
        .and_then(|key| visible.iter().position(|row| &row.key == key))
        .unwrap_or(0) as i32;
    let next = (index + delta).rem_euclid(visible.len() as i32) as usize;
    Some(visible[next].key.clone())
}

/// Reset screen-local origin when the user switches screens via rail/palette.
pub fn leave_detail(state: &mut UiState, screen: Screen) {
    state.detail_open = false;
    state.screen = screen;
    state.selected_detail = Load::Idle;
    state.recommendations = Load::Idle;
}

#[cfg(test)]
mod queue_ui_tests {
    use super::*;
    use crate::state::UiState;
    use gitpilot_core::{AttentionSnapshot, DataOrigin, Group, QueueRow, Reason, WorkKind};

    fn row(
        number: i64,
        kind: WorkKind,
        group: Group,
        repo: &str,
        author: &str,
        title: &str,
    ) -> QueueRow {
        QueueRow {
            key: WorkKey {
                kind,
                repository_id: repo.into(),
                object_id: format!("obj-{number}"),
            },
            group,
            reasons: vec![match group {
                Group::Blocked => Reason::CheckFailure,
                Group::AwaitingReview => Reason::ReviewPending,
                Group::Stale => Reason::Stale,
                Group::Unassigned => Reason::Unassigned,
            }],
            title: title.into(),
            number,
            author: author.into(),
            updated_at: chrono::Utc::now(),
            origin: DataOrigin::Demo,
            repository_name: repo.into(),
            draft: false,
            requested_reviewers: vec![],
            assignees: vec![],
            milestone: None,
            body: String::new(),
            observation: gitpilot_core::Observation::verified(),
            html_url: String::new(),
        }
    }

    fn snapshot() -> AttentionSnapshot {
        AttentionSnapshot {
            rows: vec![
                row(
                    412,
                    WorkKind::Pr,
                    Group::Blocked,
                    "acme/control-plane",
                    "maya",
                    "Harden tenant boundary checks for workspace invites",
                ),
                row(
                    176,
                    WorkKind::Pr,
                    Group::Blocked,
                    "acme/telemetry",
                    "jon",
                    "Backpressure ingestion during partition reassignment",
                ),
                row(
                    288,
                    WorkKind::Pr,
                    Group::AwaitingReview,
                    "acme/web-console",
                    "sora",
                    "Fix focus loss when refreshing the diff panel",
                ),
                row(
                    651,
                    WorkKind::Issue,
                    Group::Unassigned,
                    "acme/web-console",
                    "maya",
                    "High density mode clips command palette hints",
                ),
            ],
            repository_freshness: Default::default(),
            source_gaps: vec![],
            gaps: vec![],
            partial: false,
        }
    }

    #[test]
    fn queue_ui_filters_intersect_tabs_groups_and_search_counts() {
        let snapshot = snapshot();
        assert_eq!(
            filter_queue(&snapshot, QueueTab::AllWork, None, "").len(),
            4
        );
        assert_eq!(
            filter_queue(&snapshot, QueueTab::PullRequests, None, "").len(),
            3
        );
        assert_eq!(filter_queue(&snapshot, QueueTab::Issues, None, "").len(), 1);
        assert_eq!(
            filter_queue(&snapshot, QueueTab::AllWork, Some(Group::Blocked), "").len(),
            2
        );
        let combined = filter_queue(
            &snapshot,
            QueueTab::PullRequests,
            Some(Group::AwaitingReview),
            "focus",
        );
        assert_eq!(combined.len(), 1);
        assert_eq!(combined[0].number, 288);
        assert!(filter_queue(&snapshot, QueueTab::Issues, Some(Group::Blocked), "").is_empty());
        assert_eq!(
            filter_queue(&snapshot, QueueTab::AllWork, None, "web-console").len(),
            2
        );
        assert_eq!(
            filter_queue(&snapshot, QueueTab::AllWork, None, "#651")
                .first()
                .unwrap()
                .number,
            651
        );
    }

    #[test]
    fn queue_ui_arrow_navigation_wraps_and_nearest_restores() {
        let snapshot = snapshot();
        let visible = filter_queue(&snapshot, QueueTab::AllWork, None, "");
        let first = visible[0].key.clone();
        let second = move_selection(&visible, Some(&first), 1).unwrap();
        assert_eq!(second, visible[1].key);
        let back_to_first = move_selection(&visible, Some(&second), -1).unwrap();
        assert_eq!(back_to_first, first);
        let wrap_up = move_selection(&visible, Some(&first), -1).unwrap();
        assert_eq!(wrap_up, visible.last().unwrap().key);
        // Remove selected item; nearest visible replaces it.
        let removed = visible[1].key.clone();
        let reduced: Vec<QueueRow> = visible
            .iter()
            .filter(|row| row.key != removed)
            .cloned()
            .collect();
        let replacement = nearest_visible_key(&reduced, Some(&removed)).unwrap();
        assert!(reduced.iter().any(|row| row.key == replacement));
    }

    #[test]
    fn queue_ui_open_and_back_restore_scope_filters_search_page_scroll_and_focus() {
        let mut state = UiState::from_bootstrap(sample_bootstrap());
        state.screen = Screen::Overview;
        state.queue_tab = QueueTab::Issues;
        state.queue_filter = Some(Group::Unassigned);
        state.queue_search = "palette".into();
        state.pr_page = 2;
        state.list_scroll_offset = 140.0;
        state.focus_id = Some("row-651".into());
        let key = snapshot().rows[3].key.clone();
        open_item(&mut state, key.clone(), DetailTab::Overview);
        assert!(state.detail_open);
        assert_eq!(state.selected_key, Some(key.clone()));
        assert_eq!(state.origin_screen, Some(Screen::Overview));
        assert_eq!(state.origin_queue_tab, QueueTab::Issues);
        assert_eq!(state.origin_queue_filter, Some(Group::Unassigned));
        assert_eq!(state.origin_search, "palette");
        assert_eq!(state.origin_page, 2);
        assert_eq!(state.saved_scroll_offset, 140.0);
        // Simulate scope/filter changes while in detail.
        state.queue_tab = QueueTab::AllWork;
        state.queue_filter = None;
        state.queue_search.clear();
        state.pr_page = 0;
        state.list_scroll_offset = 0.0;
        back(&mut state);
        assert!(!state.detail_open);
        assert_eq!(state.screen, Screen::Overview);
        assert_eq!(state.queue_tab, QueueTab::Issues);
        assert_eq!(state.queue_filter, Some(Group::Unassigned));
        assert_eq!(state.queue_search, "palette");
        assert_eq!(state.pr_page, 2);
        assert!((state.list_scroll_offset - 140.0).abs() < 0.01);
        assert_eq!(state.restore_focus_id.as_deref(), Some("row-651"));
        assert_eq!(state.selected_key, Some(key));
    }

    fn sample_bootstrap() -> gitpilot_core::Bootstrap {
        gitpilot_core::Bootstrap {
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
        }
    }

    #[test]
    fn queue_ui_visible_selection_handles_wide_and_narrow_layouts() {
        let snapshot = snapshot();
        let visible = filter_queue(&snapshot, QueueTab::AllWork, None, "");
        let mut selected = None;
        let changed = ensure_visible_selection(&mut selected, &visible, true);
        assert!(changed);
        assert_eq!(selected, Some(visible[0].key.clone()));
        // Narrow layout clears hidden selection when list changes.
        let mut hidden = Some(visible[2].key.clone());
        let reduced: Vec<QueueRow> = visible
            .iter()
            .filter(|row| row.key != visible[2].key)
            .cloned()
            .collect();
        let changed = ensure_visible_selection(&mut hidden, &reduced, false);
        assert!(changed);
        assert_eq!(hidden, None);
    }
}
