CREATE TABLE IF NOT EXISTS pr_observations (
    repository_id TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
    pr_id TEXT NOT NULL REFERENCES pull_requests(id) ON DELETE CASCADE,
    head_sha TEXT NOT NULL,
    source TEXT NOT NULL,
    last_attempt_at TEXT NOT NULL,
    success INTEGER NOT NULL DEFAULT 0,
    last_success_at TEXT,
    summary TEXT,
    PRIMARY KEY (repository_id, pr_id, head_sha, source)
);

CREATE INDEX IF NOT EXISTS idx_pr_observations_pr ON pr_observations(pr_id, head_sha);
CREATE INDEX IF NOT EXISTS idx_pr_observations_repo ON pr_observations(repository_id);

INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (5, datetime('now'));
