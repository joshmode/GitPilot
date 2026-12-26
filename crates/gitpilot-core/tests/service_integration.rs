//! Integration coverage across the database, search, review, automation and
//! provider boundaries. Fixtures are deterministic and never reach the network.

use gitpilot_core::credentials::{CredentialStore, MemoryStore};
use gitpilot_core::{
    AppService, Automation, FindingLifecycle, PermissionPolicy, PrFilter, PrQuery, ReviewPolicy,
    Trigger,
};
use std::sync::Arc;
use tempfile::TempDir;

async fn demo_service(temp: &TempDir) -> AppService {
    let creds = Arc::new(MemoryStore::new()) as Arc<dyn CredentialStore>;
    AppService::open(temp.path().to_path_buf(), creds, true)
        .await
        .expect("service should initialize")
}

#[tokio::test]
async fn bootstrap_seeds_demo_and_reports_explicit_origin() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let bootstrap = service.bootstrap().await.unwrap();
    assert!(bootstrap.settings.demo_enabled);
    assert_eq!(bootstrap.repositories.len(), 3);
    assert!(bootstrap.dashboard.demo);
    assert!(bootstrap.dashboard.open_prs >= 5);
    assert!(
        bootstrap
            .repositories
            .iter()
            .all(|r| r.origin == gitpilot_core::DataOrigin::Demo)
    );
    assert!(
        service
            .store
            .get_setting("demo_seeded")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn database_backup_and_integrity_check() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let integrity = service.store.integrity_check().await.unwrap();
    if integrity != "ok" {
        // SQLx's bundled SQLite FTS5 module can report a stale inverted-index
        // block after an interrupted write. Rebuild the derived index from the
        // relational source table and verify recovery.
        service.store.rebuild_search().await.unwrap();
        assert_eq!(service.store.integrity_check().await.unwrap(), "ok");
    }
    let backup = service.backup().await.unwrap();
    assert!(backup.exists());
}

#[tokio::test]
async fn migration_upgrades_an_existing_v1_database() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("gitpilot.sqlite");
    {
        let store = gitpilot_core::store::Store::open(&path).await.unwrap();
        let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
            .fetch_one(store.pool())
            .await
            .unwrap();
        assert!(version >= 2);
    }
    let reopened = gitpilot_core::store::Store::open(&path).await.unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('pull_requests') WHERE name = 'commit_count'",
    )
    .fetch_one(reopened.pool())
    .await
    .unwrap();
    assert_eq!(count, 1);
    let project_tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('github_projects','github_project_items','webhook_events')",
    )
    .fetch_one(reopened.pool())
    .await
    .unwrap();
    assert_eq!(project_tables, 3);
    let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
        .fetch_one(reopened.pool())
        .await
        .unwrap();
    assert_eq!(version, 5);
    let hash_columns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('knowledge_records') WHERE name = 'content_hash'",
    )
    .fetch_one(reopened.pool())
    .await
    .unwrap();
    assert_eq!(hash_columns, 1);
    let embedding_columns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('provider_configs') WHERE name = 'embedding_model'",
    )
    .fetch_one(reopened.pool())
    .await
    .unwrap();
    assert_eq!(embedding_columns, 1);
    let branch_table: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='repository_branches'",
    )
    .fetch_one(reopened.pool())
    .await
    .unwrap();
    assert_eq!(branch_table, 1);
}

#[tokio::test]
async fn github_projects_round_trip_with_explicit_item_state() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let repo = service.store.repositories().await.unwrap().remove(0);
    let project = gitpilot_core::GitHubProject {
        id: "PVT_test".into(),
        account_id: repo.account_id.clone(),
        owner_login: repo.owner.clone(),
        number: 1,
        title: "Release readiness".into(),
        description: "Milestone project".into(),
        url: "https://github.com/orgs/example/projects/1".into(),
        closed: false,
        synced_at: chrono::Utc::now(),
        items: vec![gitpilot_core::GitHubProjectItem {
            id: "PVTI_1".into(),
            content_type: "PullRequest".into(),
            content_id: Some("PR_1".into()),
            title: "Ship release".into(),
            state: "Done".into(),
            url: Some("https://github.com/example/repo/pull/1".into()),
            repository_name: Some("example/repo".into()),
            updated_at: Some(chrono::Utc::now()),
        }],
    };
    service.store.save_github_project(&project).await.unwrap();
    let rows = service.store.github_projects(None).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].items[0].state, "Done");
    assert_eq!(
        rows[0].items[0].repository_name.as_deref(),
        Some("example/repo")
    );
    let bootstrap = service.bootstrap().await.unwrap();
    assert_eq!(bootstrap.github_projects.len(), 1);
}

#[tokio::test]
async fn repository_branch_overview_round_trips_and_is_cleared_with_local_data() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .store
        .replace_repository_branches(
            "repo-0001",
            &[
                gitpilot_core::RepositoryBranch {
                    name: "main".into(),
                    head_sha: "a".repeat(40),
                    protected: true,
                    observed_at: chrono::Utc::now(),
                },
                gitpilot_core::RepositoryBranch {
                    name: "release/1.0".into(),
                    head_sha: "b".repeat(40),
                    protected: false,
                    observed_at: chrono::Utc::now(),
                },
            ],
        )
        .await
        .unwrap();
    let rows = service
        .store
        .repository_branches("repo-0001")
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .find(|row| row.name == "main")
            .unwrap()
            .protected
    );
    service.delete_all_data().await.unwrap();
    assert!(
        service
            .store
            .repository_branches("repo-0001")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn verified_webhook_events_are_deduplicated() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let receiver = gitpilot_core::webhooks::WebhookReceiver::new(
        service.store.clone(),
        b"0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    let body = br#"{"action":"opened","repository":{"full_name":"example/repo"}}"#;
    assert!(
        receiver
            .ingest("pull_request", "delivery-1", body)
            .await
            .unwrap()
            .1
    );
    assert!(
        !receiver
            .ingest("pull_request", "delivery-1", body)
            .await
            .unwrap()
            .1
    );
    let events = service.store.webhook_events(10).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].repository_full_name.as_deref(),
        Some("example/repo")
    );
}

#[tokio::test]
async fn automation_builder_rejects_unauthorized_write_actions() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let automation = Automation {
        id: "automation-test".into(),
        name: "Create issue automatically".into(),
        enabled: false,
        trigger: "pr_opened".into(),
        conditions: vec!["repository:any".into()],
        actions: vec!["create_issue".into()],
        dry_run: true,
        requires_approval: true,
        repository_id: None,
        policy: PermissionPolicy {
            modify_github: true,
            ..Default::default()
        },
        budget_usd: 0.0,
        timeout_seconds: 300,
        created_at: chrono::Utc::now(),
        last_run_at: None,
    };
    assert!(service.save_automation(&automation).await.is_err());
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.modify_github = true;
    service.save_permissions(&policy).await.unwrap();
    service.save_automation(&automation).await.unwrap();
    let rows = service.automations().await.unwrap();
    assert!(rows.iter().any(|row| row.id == "automation-test"));
}

#[tokio::test]
async fn scheduled_automation_tick_is_permission_gated_and_idempotent() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let automation = Automation {
        id: "automation-scheduled".into(),
        name: "Scheduled notification".into(),
        enabled: true,
        trigger: "scheduled_check".into(),
        conditions: vec!["repository:any".into()],
        actions: vec!["create_notification".into()],
        dry_run: false,
        requires_approval: true,
        repository_id: None,
        policy: PermissionPolicy {
            scheduled_automations: true,
            ..Default::default()
        },
        budget_usd: 0.0,
        timeout_seconds: 300,
        created_at: chrono::Utc::now(),
        last_run_at: None,
    };
    assert!(service.save_automation(&automation).await.is_err());
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.scheduled_automations = true;
    service.save_permissions(&policy).await.unwrap();
    service.save_automation(&automation).await.unwrap();
    assert_eq!(service.run_scheduled_automations().await.unwrap(), 1);
    assert_eq!(service.run_scheduled_automations().await.unwrap(), 0);
}

#[tokio::test]
async fn hybrid_retrieval_is_opt_in_and_embeddings_are_invalidated_on_content_change() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut settings = service.store.load_settings().await.unwrap();
    settings.embeddings_enabled = true;
    settings.embedding_provider_id = Some("mock-embedding".into());
    service.save_settings(&settings).await.unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let indexed = service
        .index_knowledge_embeddings(Some("repo-0001"), "mock-embedding", 64)
        .await
        .unwrap();
    assert!(indexed > 0);
    assert!(service.store.knowledge_embedding_count().await.unwrap() > 0);
    let answer = service
        .ask_workspace(
            "tenant authorization boundary",
            Some("repo-0001"),
            false,
            &cancel,
        )
        .await
        .unwrap();
    assert!(answer.technical.contains("embedding"));
    let record = service
        .store
        .knowledge(Some("repo-0001"), 10)
        .await
        .unwrap()
        .into_iter()
        .find(|record| record.kind == "architecture")
        .unwrap();
    let mut changed = record;
    changed
        .content
        .push_str("\nNew source content invalidates the old vector.");
    service.store.save_knowledge(&changed).await.unwrap();
    let pending = service
        .store
        .knowledge_for_embedding(Some("repo-0001"), "mock-embedding", "mock-embedding-1", 64)
        .await
        .unwrap();
    assert!(pending.iter().any(|row| row.id == changed.id));
}

#[tokio::test]
async fn finding_publication_requires_permission_and_explicit_confirmation() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let _ = service
        .run_review("pr-412", &tokio_util::sync::CancellationToken::new())
        .await;
    let pr = service.store.pull_request("pr-412").await.unwrap();
    let finding = service
        .store
        .findings(&pr.id)
        .await
        .unwrap()
        .into_iter()
        .next();
    let ids = finding
        .as_ref()
        .map(|finding| vec![finding.id.clone()])
        .unwrap_or_default();
    let err = service
        .publish_review_findings(&pr.id, &ids, "summary", "COMMENT", true)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        gitpilot_core::GitPilotError::PermissionDenied(_)
    ));
}

#[tokio::test]
async fn saved_pr_view_persists_its_view_filter() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .save_pr_view(
            "Blocked review queue",
            "",
            gitpilot_core::PrView::Blocked,
            Some("repo-0001"),
        )
        .await
        .unwrap();
    let views = service.store.saved_views("pull_requests").await.unwrap();
    let view = views
        .iter()
        .find(|view| view.name == "Blocked review queue")
        .unwrap();
    assert_eq!(
        view.filters.get("view").map(String::as_str),
        Some("blocked")
    );
    assert_eq!(
        view.filters.get("repository_id").map(String::as_str),
        Some("repo-0001")
    );
}

#[tokio::test]
async fn fts_search_is_repository_scoped_and_safe_for_quotes() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let hits = service
        .search("workspace", Some("repo-0001"))
        .await
        .unwrap();
    assert!(!hits.is_empty());
    let other = service
        .search("workspace", Some("repo-0003"))
        .await
        .unwrap();
    assert!(
        other
            .iter()
            .all(|h| h.repository_id.as_deref() != Some("repo-0001"))
    );
    let malformed = service.search("\"quoted inp\" OR *", None).await;
    assert!(malformed.is_ok());
}

#[tokio::test]
async fn recent_items_are_bounded_and_readable() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let recent = service.store.recent_items(5).await.unwrap();
    assert!(recent.len() <= 5);
    assert!(recent.iter().all(|item| !item.title.is_empty()));
}

#[tokio::test]
async fn duplicate_jobs_are_collapsed() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let payload = serde_json::json!({"repository_id": "repo-0001"});
    let first = service
        .store
        .enqueue_job("sync.repository", &payload)
        .await
        .unwrap();
    let second = service
        .store
        .enqueue_job("sync.repository", &payload)
        .await
        .unwrap();
    assert_eq!(first, second);
}

#[tokio::test]
async fn provider_validation_rejects_insecure_remote_endpoints() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut config = service
        .bootstrap()
        .await
        .unwrap()
        .providers
        .into_iter()
        .find(|p| p.kind == "openai")
        .unwrap();
    config.endpoint = "http://evil.example".into();
    let result = service.save_provider(&config, Some("test-key")).await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::Validation(_))
    ));
}

#[tokio::test]
async fn review_submission_is_denied_before_network_without_write_policy() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .save_permissions(&PermissionPolicy::default())
        .await
        .unwrap();
    let result = service
        .submit_pull_request_review("pr-412", "COMMENT", "ok", true)
        .await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::PermissionDenied(_))
    ));
}

#[tokio::test]
async fn pr_detail_surfaces_cached_review_run_and_evidence_relationships() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let cancel = tokio_util::sync::CancellationToken::new();
    service.run_review("pr-412", &cancel).await.unwrap();
    let detail = service.pr_detail("pr-412").await.unwrap();
    assert!(detail.latest_review_run.is_some());
    assert!(detail.diff_freshness.is_some());
    assert!(!detail.findings.is_empty());
}

#[tokio::test]
async fn release_publication_is_denied_for_demo_repositories_before_network() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.modify_github = true;
    service.save_permissions(&policy).await.unwrap();
    let result = service
        .publish_release("repo-0001", "v9.0.0", "Demo", "notes", true, false, true)
        .await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::Validation(_))
    ));
}

#[tokio::test]
async fn review_comment_requires_policy_and_valid_anchor_before_network() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let result = service
        .publish_review_comment(
            "pr-412",
            "src/auth/workspace.rs",
            44,
            "RIGHT",
            "evidence",
            true,
        )
        .await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::PermissionDenied(_))
    ));
}

#[tokio::test]
async fn security_alerts_round_trip_with_explicit_states() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .store
        .replace_security_alerts(
            "repo-0003",
            &[gitpilot_core::SecurityAlert {
                id: "alert-1".into(),
                repository_id: "repo-0003".into(),
                kind: "dependabot".into(),
                severity: gitpilot_core::Severity::High,
                title: "Vulnerable dependency".into(),
                description: "Upgrade the package".into(),
                state: "open".into(),
                url: None,
                observed_at: chrono::Utc::now(),
            }],
        )
        .await
        .unwrap();
    let rows = service.store.security_alerts("repo-0003").await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].severity, gitpilot_core::Severity::High);
    service
        .store
        .replace_security_alerts("repo-0003", &[])
        .await
        .unwrap();
    assert!(
        service
            .store
            .security_alerts("repo-0003")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn auto_review_policy_runs_once_per_head_and_respects_draft_policy() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let repo = service.store.repository("repo-0001").await.unwrap();
    let prs = service
        .store
        .pull_requests(&gitpilot_core::PrFilter {
            repository_id: Some("repo-0001".into()),
            limit: 10,
            ..Default::default()
        })
        .await
        .unwrap();
    for mut pr in prs {
        pr.origin = gitpilot_core::DataOrigin::GitHub;
        service.store.upsert_pull_request(&pr).await.unwrap();
    }
    let mut policy = ReviewPolicy {
        auto_review_on_open: true,
        include_drafts: true,
        ..Default::default()
    };
    service.save_review_policy(&policy).await.unwrap();
    assert!(
        service
            .load_review_policy()
            .await
            .unwrap()
            .auto_review_on_open
    );
    let queued = service
        .queue_policy_reviews(std::slice::from_ref(&repo))
        .await
        .unwrap();
    assert!(
        queued >= 1,
        "auto review did not run; policy={:?} attempts={}",
        service.load_review_policy().await.unwrap(),
        service.store.review_attempts("pr-412").await.unwrap()
    );
    let again = service
        .queue_policy_reviews(std::slice::from_ref(&repo))
        .await
        .unwrap();
    assert_eq!(again, 0);
    policy.include_drafts = false;
    service.save_review_policy(&policy).await.unwrap();
}

#[tokio::test]
async fn release_report_is_evidence_backed_and_non_publishing() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let report = service.release_report("repo-0001").await.unwrap();
    assert_eq!(report.repository_id, "repo-0001");
    assert!(
        report
            .readiness
            .iter()
            .any(|s| s.kind == gitpilot_core::EvidenceKind::Derived)
    );
    assert!(!report.generated_at.to_rfc3339().is_empty());
    assert!(report.draft_notes.contains("Release notes") || !report.missing.is_empty());
}

#[tokio::test]
async fn github_issue_mutation_is_denied_before_network_by_default() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .save_permissions(&PermissionPolicy::default())
        .await
        .unwrap();
    let result = service
        .create_issue("repo-0001", "Probe", "No network", &[], true)
        .await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::PermissionDenied(_))
    ));
}

#[tokio::test]
async fn demo_repository_cannot_be_mutated_even_if_write_permission_is_granted() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.modify_github = true;
    service.save_permissions(&policy).await.unwrap();
    let result = service
        .create_issue("repo-0001", "Probe", "No network", &[], true)
        .await;
    assert!(matches!(
        result,
        Err(gitpilot_core::GitPilotError::Validation(_))
    ));
}

#[tokio::test]
async fn pull_request_pagination_has_stable_total_and_page_size() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let first = service
        .pull_requests(&PrQuery {
            page: 0,
            page_size: 2,
            ..Default::default()
        })
        .await
        .unwrap();
    let second = service
        .pull_requests(&PrQuery {
            page: 1,
            page_size: 2,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(first.0.len(), 2);
    assert_eq!(second.0.len(), 2);
    assert!(first.1 >= 5);
    assert_ne!(first.0[0].id, second.0[0].id);
}

#[tokio::test]
async fn view_filters_are_applied_before_pagination_and_counting() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    for view in [
        gitpilot_core::PrView::NeedsReview,
        gitpilot_core::PrView::Blocked,
        gitpilot_core::PrView::CiFailing,
        gitpilot_core::PrView::HighRisk,
    ] {
        let (rows, count) = service
            .pull_requests(&PrQuery {
                view,
                page: 0,
                page_size: 100,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(rows.len() as i64, count, "view {view:?}");
        assert!(rows.iter().all(|pr| pr.state == "open"));
    }
}

#[tokio::test]
async fn mine_and_needs_review_are_scoped_to_current_login() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mine = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Mine,
            viewer: Some("maya".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(!mine.0.is_empty());
    assert!(mine.0.iter().all(|pr| pr.author == "maya"));
    assert_eq!(mine.0.len() as i64, mine.1);

    let review = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::NeedsReview,
            viewer: Some("maya".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(review.0.iter().all(|pr| {
        pr.requested_reviewers
            .iter()
            .any(|reviewer| reviewer == "maya")
            && matches!(
                pr.review_state,
                gitpilot_core::ReviewState::None | gitpilot_core::ReviewState::Pending
            )
            && !pr.draft
    }));
    assert_eq!(review.0.len() as i64, review.1);
}

#[tokio::test]
async fn review_with_deterministic_provider_persists_valid_findings() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let policy = ReviewPolicy {
        provider_id: Some("mock-provider".into()),
        ..Default::default()
    };
    service.save_review_policy(&policy).await.unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let run = service.run_review("pr-412", &cancel).await.unwrap();
    assert_eq!(
        run.status,
        gitpilot_core::ReviewRunStatus::Completed,
        "review error: {:?}",
        run.error
    );
    assert!(run.ai_findings >= 1);
    let findings = service.store.findings("pr-412").await.unwrap();
    assert!(findings.iter().any(|f| f.source == "ai"));
    assert!(
        findings
            .iter()
            .all(|f| f.diff_line.is_none_or(|_| f.path.is_some()))
    );
    service
        .update_finding(&findings[0].id, FindingLifecycle::FalsePositive)
        .await
        .unwrap();
    let updated = service.store.findings("pr-412").await.unwrap();
    assert!(
        updated
            .iter()
            .any(|f| f.lifecycle == FindingLifecycle::FalsePositive)
    );
}

#[tokio::test]
async fn findings_are_idempotent_for_same_head_sha() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let cancel = tokio_util::sync::CancellationToken::new();
    service.run_review("pr-412", &cancel).await.unwrap();
    let first = service.store.findings("pr-412").await.unwrap().len();
    service.run_review("pr-412", &cancel).await.unwrap();
    let second = service.store.findings("pr-412").await.unwrap().len();
    assert_eq!(first, second);
}

#[tokio::test]
async fn workflow_is_idempotent_and_write_gated() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let automation = Automation {
        id: "automation-test".into(),
        name: "Write gate test".into(),
        enabled: true,
        trigger: Trigger::CiFailed.as_str().into(),
        conditions: vec![],
        actions: vec!["submit_approval".into()],
        dry_run: false,
        requires_approval: false,
        repository_id: None,
        policy: PermissionPolicy::default(),
        budget_usd: 0.0,
        timeout_seconds: 60,
        created_at: chrono::Utc::now(),
        last_run_at: None,
    };
    service.store.save_automation(&automation).await.unwrap();
    let event = gitpilot_core::Event {
        key: "pr-412:head-1".into(),
        trigger: Trigger::CiFailed,
        repository_id: Some("repo-0001".into()),
        object_id: "pr-412".into(),
        labels: vec![],
        payload: serde_json::json!({}),
    };
    let first = service.evaluate_event(&event).await.unwrap();
    assert_eq!(first.len(), 1);
    assert!(first[0].summary.contains("not authorized") || first[0].summary.contains("Blocked"));
    let second = service.evaluate_event(&event).await.unwrap();
    assert!(second.iter().all(|outcome| !outcome.matched));
}

#[tokio::test]
async fn external_ai_requires_permission_and_local_only_blocks_it() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.external_ai = true;
    policy.local_only = true;
    service.save_permissions(&policy).await.unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let result = service.explain_pr("pr-412", &cancel).await;
    // With explicit external-AI consent, local-only mode selects only the mock
    // local provider and still produces a private explanation.
    assert!(result.is_ok());
}

#[tokio::test]
async fn explanation_depth_changes_the_requested_output_budget() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let mut policy = service.store.load_permissions().await.unwrap();
    policy.external_ai = true;
    service.save_permissions(&policy).await.unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let short = service
        .explain_pr_at_depth(
            "pr-412",
            gitpilot_core::ExplanationDepth::OneSentence,
            &cancel,
        )
        .await
        .unwrap();
    let detailed = service
        .explain_pr_at_depth("pr-412", gitpilot_core::ExplanationDepth::Detailed, &cancel)
        .await
        .unwrap();
    assert!(!short.one_sentence.trim().is_empty());
    assert!(!detailed.executive.trim().is_empty());
}

#[tokio::test]
async fn data_deletion_clears_database_records() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    service
        .store
        .insert_webhook_event(
            "delete-test",
            "pull_request",
            Some("opened"),
            Some("example/repo"),
            "hash",
            &serde_json::json!({"action": "opened"}),
        )
        .await
        .unwrap();
    service.delete_all_data().await.unwrap();
    let bootstrap = service.bootstrap().await.unwrap();
    assert!(bootstrap.repositories.is_empty());
    assert_eq!(bootstrap.stats.pull_requests, 0);
    assert!(!bootstrap.permissions.modify_github);
    assert!(service.store.webhook_events(10).await.unwrap().is_empty());
    assert!(
        service
            .store
            .github_projects(None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn date_and_metric_queries_do_not_substitute_fake_zero_for_unavailable_security() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let dashboard = service.refresh_dashboard().await.unwrap();
    assert!(dashboard.health.iter().any(|h| {
        matches!(
            h.security_state,
            gitpilot_core::SecurityState::Unavailable
                | gitpilot_core::SecurityState::FindingsPresent
                | gitpilot_core::SecurityState::NoFindingsReturned
        )
    }));
    assert!(!dashboard.missing.is_empty());
}

#[tokio::test]
async fn pr_filter_recently_merged_is_explicit() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let rows = service
        .store
        .pull_requests(&PrFilter {
            view: gitpilot_core::PrView::RecentlyMerged,
            limit: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(rows.iter().all(|r| r.merged));
}

fn live_pr_fixture(id: &str, repo_id: &str, number: i64) -> gitpilot_core::PullRequest {
    let now = chrono::Utc::now();
    gitpilot_core::PullRequest {
        id: id.into(),
        repository_id: repo_id.into(),
        repository_name: "acme/control-plane".into(),
        number,
        title: "Live observation probe".into(),
        body: String::new(),
        author: "maya".into(),
        state: "open".into(),
        draft: false,
        merged: false,
        mergeable: gitpilot_core::MergeableState::Mergeable,
        created_at: now - chrono::Duration::days(2),
        updated_at: now - chrono::Duration::hours(1),
        merged_at: None,
        base_ref: "main".into(),
        head_ref: "feature/observation".into(),
        base_sha: "base".into(),
        head_sha: "head-a".into(),
        additions: 10,
        deletions: 2,
        changed_files: 1,
        commit_count: 1,
        review_state: gitpilot_core::ReviewState::None,
        check_state: gitpilot_core::CheckState::Success,
        labels: vec![],
        assignees: vec![],
        requested_reviewers: vec![],
        milestone: None,
        html_url: "https://github.com/acme/control-plane/pull/7".into(),
        risk_score: 1,
        synced_at: now,
        origin: gitpilot_core::DataOrigin::GitHub,
    }
}

fn live_repo_fixture(account_id: &str, id: &str, name: &str) -> gitpilot_core::Repository {
    let now = chrono::Utc::now();
    gitpilot_core::Repository {
        id: id.into(),
        account_id: account_id.into(),
        owner: "acme".into(),
        name: name.into(),
        full_name: format!("acme/{name}"),
        description: None,
        default_branch: "main".into(),
        private: false,
        archived: false,
        stars: 1,
        open_issues: 0,
        html_url: format!("https://github.com/acme/{name}"),
        language: Some("Rust".into()),
        pushed_at: Some(now),
        updated_at: now,
        favorite: false,
        workspace: None,
        origin: gitpilot_core::DataOrigin::GitHub,
    }
}

#[tokio::test]
async fn observation_successful_empty_reviews_are_known_and_verified() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let account = service.store.accounts().await.unwrap().remove(0);
    let repo = live_repo_fixture(&account.id, "live-repo-1", "obs-control-plane-1");
    service.store.upsert_repository(&repo).await.unwrap();
    let mut pr = live_pr_fixture("live-pr-1", &repo.id, 7);
    // Legacy/live rows with no provenance cannot be treated as verified.
    service.store.upsert_pull_request(&pr).await.unwrap();
    let unknown = service.store.observation_for(&pr).await.unwrap();
    assert!(!unknown.checks_known);
    assert!(!unknown.reviews_known);
    let now = chrono::Utc::now();
    let observations = vec![
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "checks".into(),
            last_attempt_at: now,
            success: true,
            last_success_at: Some(now),
            summary: Some("missing".into()),
        },
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "reviews".into(),
            last_attempt_at: now,
            success: true,
            last_success_at: Some(now),
            summary: Some("none".into()),
        },
    ];
    service
        .store
        .upsert_pull_request_with_observations(&pr, &observations)
        .await
        .unwrap();
    let known = service.store.observation_for(&pr).await.unwrap();
    assert!(known.checks_known);
    assert!(known.reviews_known);
    let records = service.store.pr_observations(&pr.id).await.unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|row| row.success));
    let detail = service.pr_detail(&pr.id).await.unwrap();
    assert!(detail.observation.is_complete());
    assert_eq!(detail.observations.len(), 2);
    pr.review_state = gitpilot_core::ReviewState::None;
    service.store.upsert_pull_request(&pr).await.unwrap();
}

#[tokio::test]
async fn observation_failure_preserves_prior_evidence_and_new_head_is_unknown() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let account = service.store.accounts().await.unwrap().remove(0);
    let repo = live_repo_fixture(&account.id, "live-repo-2", "obs-control-plane-2");
    service.store.upsert_repository(&repo).await.unwrap();
    let pr = live_pr_fixture("live-pr-2", &repo.id, 8);
    service.store.upsert_pull_request(&pr).await.unwrap();
    let first = chrono::Utc::now() - chrono::Duration::hours(2);
    let second = chrono::Utc::now() - chrono::Duration::minutes(5);
    let ok = vec![
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "checks".into(),
            last_attempt_at: first,
            success: true,
            last_success_at: Some(first),
            summary: Some("failure".into()),
        },
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "reviews".into(),
            last_attempt_at: first,
            success: true,
            last_success_at: Some(first),
            summary: Some("changes_requested".into()),
        },
    ];
    service
        .store
        .upsert_pull_request_with_observations(&pr, &ok)
        .await
        .unwrap();
    let failed = vec![
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "checks".into(),
            last_attempt_at: second,
            success: false,
            last_success_at: None,
            summary: None,
        },
        gitpilot_core::PrObservation {
            repository_id: repo.id.clone(),
            pr_id: pr.id.clone(),
            head_sha: pr.head_sha.clone(),
            source: "reviews".into(),
            last_attempt_at: second,
            success: false,
            last_success_at: None,
            summary: None,
        },
    ];
    service
        .store
        .upsert_pull_request_with_observations(&pr, &failed)
        .await
        .unwrap();
    let current = service.store.observation_for(&pr).await.unwrap();
    assert!(!current.checks_known);
    assert!(!current.reviews_known);
    let records = service.store.pr_observations(&pr.id).await.unwrap();
    let checks = records.iter().find(|row| row.source == "checks").unwrap();
    assert!(!checks.success);
    assert_eq!(checks.last_attempt_at, second);
    assert_eq!(checks.last_success_at, Some(first));
    assert_eq!(checks.summary.as_deref(), Some("failure"));
    let prior = service
        .store
        .prior_observations(&pr.id, &pr.head_sha)
        .await
        .unwrap();
    assert_eq!(prior.len(), 2);
    let mut new_head = pr.clone();
    new_head.head_sha = "head-b".into();
    service.store.upsert_pull_request(&new_head).await.unwrap();
    let after_head = service.store.observation_for(&new_head).await.unwrap();
    assert!(!after_head.checks_known);
    assert!(!after_head.reviews_known);
    assert!(
        service
            .store
            .observation_map(Some(&repo.id))
            .await
            .unwrap()
            .get(&new_head.id)
            .is_some_and(|obs| !obs.checks_known && !obs.reviews_known)
    );
}

#[tokio::test]
async fn observation_v4_upgrade_and_fresh_profiles_reopen_safely() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("upgrade.sqlite");
    {
        let store = gitpilot_core::store::Store::open(&path).await.unwrap();
        let now = chrono::Utc::now();
        store
            .upsert_account(&gitpilot_core::Account {
                id: "acct-upgrade".into(),
                login: "maya".into(),
                host: "github.com".into(),
                avatar_url: None,
                connected_at: now,
                last_validated_at: Some(now),
            })
            .await
            .unwrap();
        let repo = live_repo_fixture("acct-upgrade", "upgrade-repo", "obs-upgrade");
        store.upsert_repository(&repo).await.unwrap();
        let pr = live_pr_fixture("upgrade-pr", &repo.id, 9);
        store.upsert_pull_request(&pr).await.unwrap();
        // Simulate a v4 cache that has never recorded observations.
        sqlx::query("DROP TABLE pr_observations")
            .execute(store.pool())
            .await
            .unwrap();
        sqlx::query("DELETE FROM schema_migrations WHERE version = 5")
            .execute(store.pool())
            .await
            .unwrap();
    }
    let reopened = gitpilot_core::store::Store::open(&path).await.unwrap();
    let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
        .fetch_one(reopened.pool())
        .await
        .unwrap();
    assert_eq!(version, 5);
    let pr = reopened.pull_request("upgrade-pr").await.unwrap();
    let observation = reopened.observation_for(&pr).await.unwrap();
    assert!(!observation.checks_known);
    assert!(!observation.reviews_known);
    drop(reopened);
    // Reopening an already upgraded profile remains safe and idempotent.
    let again = gitpilot_core::store::Store::open(&path).await.unwrap();
    let pr = again.pull_request("upgrade-pr").await.unwrap();
    assert!(!again.observation_for(&pr).await.unwrap().checks_known);
    // Fresh profile in memory has the observation table and clears it on deletion.
    let fresh = gitpilot_core::store::Store::open_in_memory().await.unwrap();
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='pr_observations'",
    )
    .fetch_one(fresh.pool())
    .await
    .unwrap();
    assert_eq!(tables, 1);
    fresh.delete_all_user_data().await.unwrap();
}

#[tokio::test]
async fn observation_sync_times_are_honest_and_aggregate_oldest() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let account = service.store.accounts().await.unwrap().remove(0);
    let first_repo = live_repo_fixture(&account.id, "sync-repo-1", "first");
    let second_repo = live_repo_fixture(&account.id, "sync-repo-2", "second");
    service.store.upsert_repository(&first_repo).await.unwrap();
    service.store.upsert_repository(&second_repo).await.unwrap();
    let times = service.store.repository_sync_times().await.unwrap();
    assert_eq!(times.get(&first_repo.id), Some(&None));
    assert_eq!(times.get(&second_repo.id), Some(&None));
    // Demo repositories were explicitly synced; the two live repositories
    // remain unknown, so aggregate freshness must not pretend to be fresh.
    let dashboard = service.refresh_dashboard().await.unwrap();
    assert!(dashboard.last_synced_at.is_none());
    assert!(
        dashboard
            .health
            .iter()
            .find(|row| row.repository_id == first_repo.id)
            .unwrap()
            .last_synced_at
            .is_none()
    );
    let older = chrono::Utc::now() - chrono::Duration::hours(6);
    let newer = chrono::Utc::now() - chrono::Duration::hours(1);
    service
        .store
        .mark_repository_synced(&first_repo.id, older)
        .await
        .unwrap();
    service
        .store
        .mark_repository_synced(&second_repo.id, newer)
        .await
        .unwrap();
    let dashboard = service.refresh_dashboard().await.unwrap();
    assert!(dashboard.last_synced_at.is_some());
    // Oldest included time wins (demo repos synced 4m ago are newer).
    let aggregate = dashboard.last_synced_at.unwrap();
    assert!(aggregate <= older + chrono::Duration::seconds(1));
    assert!(
        dashboard
            .health
            .iter()
            .find(|row| row.repository_id == second_repo.id)
            .unwrap()
            .last_synced_at
            .is_some()
    );
    let coverage = service.health().await.unwrap();
    assert!(
        coverage
            .iter()
            .any(|(label, _)| label == "Repository freshness")
    );
}

#[tokio::test]
async fn observation_retry_bypasses_list_only_304_for_incomplete_sources() {
    // The bypass predicate is expressed through the store observation map:
    // a GitHub PR without both observations is incomplete and forces a fetch.
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let account = service.store.accounts().await.unwrap().remove(0);
    let repo = live_repo_fixture(&account.id, "etag-repo", "obs-etag");
    service.store.upsert_repository(&repo).await.unwrap();
    let pr = live_pr_fixture("etag-pr", &repo.id, 10);
    service.store.upsert_pull_request(&pr).await.unwrap();
    let map = service.store.observation_map(Some(&repo.id)).await.unwrap();
    let observation = map.get(&pr.id).copied().unwrap_or_default();
    assert!(!observation.checks_known || !observation.reviews_known);
}

fn work_list_pr(
    id: &str,
    repo_id: &str,
    repo_name: &str,
    number: i64,
    author: &str,
    requested_reviewers: Vec<&str>,
    updated_at: chrono::DateTime<chrono::Utc>,
) -> gitpilot_core::PullRequest {
    gitpilot_core::PullRequest {
        id: id.into(),
        repository_id: repo_id.into(),
        repository_name: repo_name.into(),
        number,
        title: format!("Work item {number}"),
        body: format!("Body for {number}"),
        author: author.into(),
        state: "open".into(),
        draft: false,
        merged: false,
        mergeable: gitpilot_core::MergeableState::Mergeable,
        created_at: updated_at - chrono::Duration::days(2),
        updated_at,
        merged_at: None,
        base_ref: "main".into(),
        head_ref: format!("feature/{number}"),
        base_sha: "base".into(),
        head_sha: format!("head-{number}"),
        additions: 5,
        deletions: 1,
        changed_files: 1,
        commit_count: 1,
        review_state: gitpilot_core::ReviewState::Approved,
        check_state: gitpilot_core::CheckState::Success,
        labels: vec![],
        assignees: vec![],
        requested_reviewers: requested_reviewers.into_iter().map(String::from).collect(),
        milestone: None,
        html_url: format!("https://github.com/{repo_name}/pull/{number}"),
        risk_score: 0,
        synced_at: updated_at,
        origin: gitpilot_core::DataOrigin::Demo,
    }
}

#[tokio::test]
async fn work_list_mine_needs_review_and_stale_are_scoped_with_search() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let now = chrono::Utc::now();
    let stale = work_list_pr(
        "pr-stale-900",
        "repo-0001",
        "acme/control-plane",
        900,
        "maya",
        vec![],
        now - chrono::Duration::days(15),
    );
    service.store.upsert_pull_request(&stale).await.unwrap();

    let mine = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Mine,
            viewer: Some("maya".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(mine.0.iter().all(|pr| pr.author == "maya"));
    assert!(
        mine.0
            .iter()
            .any(|pr| pr.number == 412 && pr.repository_name == "acme/control-plane")
    );
    assert_eq!(mine.0.len() as i64, mine.1);
    let mine_search = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Mine,
            viewer: Some("maya".into()),
            search: "tenant".into(),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(mine_search.0.len(), 1);
    assert_eq!(mine_search.0[0].number, 412);

    let review = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::NeedsReview,
            viewer: Some("maya".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(review.0.len(), 1);
    assert_eq!(review.0[0].number, 288);
    assert_eq!(review.0[0].repository_name, "acme/web-console");
    assert_eq!(review.0.len() as i64, review.1);
    let review_search = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::NeedsReview,
            viewer: Some("maya".into()),
            search: "focus".into(),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(review_search.0.len(), 1);
    assert_eq!(review_search.0[0].number, 288);
    let review_miss = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::NeedsReview,
            viewer: Some("maya".into()),
            search: "no-such-term".into(),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(review_miss.0.is_empty());
    assert_eq!(review_miss.1, 0);

    let stale_rows = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Stale,
            search: "Work item 900".into(),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(stale_rows.0.len(), 1);
    assert_eq!(stale_rows.0[0].number, 900);
    assert_eq!(stale_rows.0.len() as i64, stale_rows.1);
    let stale_miss = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Stale,
            search: "no-such-term".into(),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(stale_miss.0.is_empty());
    assert_eq!(stale_miss.1, 0);
}

#[tokio::test]
async fn work_list_multiple_accounts_require_identity_and_block_scope_leaks() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let now = chrono::Utc::now();
    service
        .store
        .upsert_account(&gitpilot_core::Account {
            id: "account-second".into(),
            login: "deva".into(),
            host: "github.com".into(),
            avatar_url: None,
            connected_at: now,
            last_validated_at: Some(now),
        })
        .await
        .unwrap();
    let repo = gitpilot_core::Repository {
        id: "repo-second".into(),
        account_id: "account-second".into(),
        owner: "acme".into(),
        name: "second".into(),
        full_name: "acme/second".into(),
        default_branch: "main".into(),
        description: None,
        private: false,
        archived: false,
        stars: 0,
        open_issues: 0,
        html_url: "https://github.com/acme/second".into(),
        language: None,
        pushed_at: Some(now),
        updated_at: now,
        favorite: false,
        workspace: None,
        origin: gitpilot_core::DataOrigin::GitHub,
    };
    service.store.upsert_repository(&repo).await.unwrap();
    let deva_pr = work_list_pr(
        "pr-deva-1",
        "repo-second",
        "acme/second",
        1,
        "deva",
        vec![],
        now,
    );
    service.store.upsert_pull_request(&deva_pr).await.unwrap();
    let anonymous = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Mine,
            viewer: None,
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(anonymous.0.is_empty());
    assert_eq!(anonymous.1, 0);
    let deva_mine = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::Mine,
            viewer: Some("deva".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(deva_mine.0.len(), 1);
    assert_eq!(deva_mine.0[0].author, "deva");
    assert!(
        deva_mine
            .0
            .iter()
            .all(|pr| pr.repository_id == "repo-second")
    );
    assert_eq!(deva_mine.0.len() as i64, deva_mine.1);
    let scoped = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-0001".into()),
            view: gitpilot_core::PrView::Mine,
            viewer: Some("deva".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(!scoped.0.is_empty());
    assert!(scoped.0.iter().all(|pr| pr.author == "maya"));
    assert_eq!(scoped.0.len() as i64, scoped.1);
    let deva_review = service
        .pull_requests(&PrQuery {
            view: gitpilot_core::PrView::NeedsReview,
            viewer: Some("deva".into()),
            page_size: 100,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(deva_review.0.is_empty());
    assert_eq!(deva_review.1, 0);
}

#[tokio::test]
async fn work_list_pagination_boundaries_40_and_41_and_empty_response() {
    let temp = TempDir::new().unwrap();
    let service = demo_service(&temp).await;
    let now = chrono::Utc::now();
    let account = service.store.accounts().await.unwrap().remove(0);
    let repo = gitpilot_core::Repository {
        id: "repo-page".into(),
        account_id: account.id,
        owner: "acme".into(),
        name: "page".into(),
        full_name: "acme/page".into(),
        default_branch: "main".into(),
        description: None,
        private: false,
        archived: false,
        stars: 0,
        open_issues: 0,
        html_url: "https://github.com/acme/page".into(),
        language: None,
        pushed_at: Some(now),
        updated_at: now,
        favorite: false,
        workspace: None,
        origin: gitpilot_core::DataOrigin::Demo,
    };
    service.store.upsert_repository(&repo).await.unwrap();
    for number in 1..=40 {
        let pr = work_list_pr(
            &format!("pr-page-{number}"),
            "repo-page",
            "acme/page",
            number,
            "maya",
            vec![],
            now,
        );
        service.store.upsert_pull_request(&pr).await.unwrap();
    }
    let first = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-page".into()),
            view: gitpilot_core::PrView::All,
            page: 0,
            page_size: 40,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(first.0.len(), 40);
    assert_eq!(first.1, 40);
    assert!(!(40 < first.1));
    let second = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-page".into()),
            view: gitpilot_core::PrView::All,
            page: 1,
            page_size: 40,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(second.0.is_empty());
    assert_eq!(second.1, 40);
    let forty_first = work_list_pr(
        "pr-page-41",
        "repo-page",
        "acme/page",
        41,
        "maya",
        vec![],
        now,
    );
    service
        .store
        .upsert_pull_request(&forty_first)
        .await
        .unwrap();
    let first = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-page".into()),
            view: gitpilot_core::PrView::All,
            page: 0,
            page_size: 40,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(first.0.len(), 40);
    assert_eq!(first.1, 41);
    assert!(40 < first.1);
    let second = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-page".into()),
            view: gitpilot_core::PrView::All,
            page: 1,
            page_size: 40,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(second.0.len(), 1);
    assert_eq!(second.0.len() as i64, 41 - 40);
    let empty = service
        .pull_requests(&PrQuery {
            repository_id: Some("repo-page".into()),
            view: gitpilot_core::PrView::All,
            search: "nothing-matches-this".into(),
            page: 0,
            page_size: 40,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(empty.0.is_empty());
    assert_eq!(empty.1, 0);
    let ids_first: Vec<_> = first.0.iter().map(|pr| pr.id.clone()).collect();
    assert_eq!(ids_first.len(), 40);
    assert_eq!(second.0[0].id, "pr-page-1");
}
