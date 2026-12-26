use crate::components;
use crate::state::UiState;
use crate::theme::Tokens;
use eframe::egui::{self, Layout, RichText};
use gitpilot_core::{AppService, SecurityState, Severity};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn show(
    ui: &mut egui::Ui,
    state: &mut UiState,
    tokens: &Tokens,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<crate::state::UiEvent>,
) {
    if !state.security_requested {
        state.security_requested = true;
        let service = Arc::clone(service);
        let tx = tx.clone();
        let repositories = state.bootstrap.repositories.clone();
        runtime.spawn(async move {
            let mut rows = Vec::new();
            for repo in repositories {
                if let Ok(mut alerts) = service.store.security_alerts(&repo.id).await {
                    rows.append(&mut alerts);
                }
            }
            let _ = tx.send(crate::state::UiEvent::SecurityAlerts(rows));
        });
    }
    components::page_header(
        ui,
        tokens,
        "Quality & security",
        "Explicit coverage labels, per-source recovery and evidence states",
        |ui| {
            ui.label(
                RichText::new("Absence of alerts is not proof of security")
                    .size(10.0)
                    .color(tokens.warning),
            );
        },
    );
    ui.columns(2, |columns| {
        let left = &mut columns[0];
        components::section_header(left, tokens, "Security visibility", None);
        for health in &state.bootstrap.dashboard.health {
            components::panel(tokens).show(left, |ui| {
                let (color, label) = security_coverage_label(health.security_state, tokens);
                ui.horizontal_wrapped(|ui| {
                    components::badge(ui, tokens, label, color);
                    ui.label(
                        RichText::new(&health.name)
                            .size(tokens.small())
                            .color(tokens.text),
                    );
                });
                ui.label(
                    RichText::new(match health.security_state {
                        SecurityState::NotChecked => {
                            "Security alerts have not been checked for this repository. Absence of data is not an all-clear."
                        }
                        SecurityState::Unavailable => {
                            "The security endpoint was unavailable or not permitted. Retry sync or review access settings."
                        }
                        SecurityState::NoFindingsReturned => {
                            "A checked response returned no open alerts. This covers only sources GitHub exposed."
                        }
                        SecurityState::FindingsPresent => {
                            "Observed open alerts are listed below with severity and source links."
                        }
                    })
                    .size(tokens.micro())
                    .color(tokens.text_faint),
                );
                if matches!(
                    health.security_state,
                    SecurityState::NotChecked | SecurityState::Unavailable
                ) {
                    ui.horizontal_wrapped(|ui| {
                        if components::button(ui, tokens, "Retry sync").clicked() {
                            let service = Arc::clone(service);
                            let tx = tx.clone();
                            runtime.spawn(async move {
                                match service.enqueue_sync().await {
                                    Ok(job_id) => {
                                        let _ = tx.send(crate::state::UiEvent::Toast(format!(
                                            "Sync queued ({job_id}) to retry security coverage."
                                        )));
                                    }
                                    Err(error) => {
                                        let _ = tx.send(crate::state::UiEvent::Error(
                                            error.user_message(),
                                        ));
                                    }
                                }
                            });
                        }
                        if components::button(ui, tokens, "Access settings").clicked() {
                            state.settings_tab = crate::state::SettingsTab::GitHub;
                            state.screen = crate::nav::Screen::Settings;
                        }
                    });
                }
            });
            left.add_space(4.0);
        }
        let right = &mut columns[1];
        components::section_header(right, tokens, "CI & review debt", None);
        for health in &state.bootstrap.dashboard.health {
            components::panel(tokens).show(right, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&health.name)
                            .size(12.0)
                            .strong()
                            .color(tokens.text),
                    );
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if health.failing_checks > 0 {
                            components::badge(
                                ui,
                                tokens,
                                &format!("{} CI failing", health.failing_checks),
                                tokens.danger,
                            );
                        }
                        if health.review_backlog > 0 {
                            components::badge(
                                ui,
                                tokens,
                                &format!("{} review debt", health.review_backlog),
                                tokens.warning,
                            );
                        }
                    });
                });
            });
            right.add_space(4.0);
        }
    });
    ui.add_space(10.0);
    components::section_header(
        ui,
        tokens,
        "Open security alerts",
        Some("Code scanning, Dependabot and secret scanning"),
    );
    if state.security_alerts.is_empty() {
        let coverage_summary = security_evidence_summary(&state.bootstrap.dashboard.health);
        ui.label(
            RichText::new(coverage_summary)
                .size(tokens.meta())
                .color(tokens.text_faint),
        );
    }
    for alert in state.security_alerts.iter().take(30) {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                components::severity_badge(ui, tokens, alert.severity);
                components::badge(ui, tokens, &alert.kind, tokens.info);
                ui.label(
                    RichText::new(&alert.title)
                        .size(12.0)
                        .strong()
                        .color(tokens.text),
                );
            });
            ui.label(
                RichText::new(&alert.description)
                    .size(10.5)
                    .color(tokens.text_muted),
            );
            if let Some(url) = &alert.url
                && ui.small_button("Open on GitHub").clicked()
            {
                let _ = webbrowser::open(url);
            }
        });
        ui.add_space(4.0);
    }
    components::section_header(
        ui,
        tokens,
        "High-confidence findings",
        Some("Persisted private review output with evidence"),
    );
    let mut findings: Vec<_> = state
        .pr_detail
        .as_ref()
        .map(|d| d.findings.clone())
        .unwrap_or_default();
    findings.sort_by(|a, b| {
        severity_rank(b.severity)
            .cmp(&severity_rank(a.severity))
            .then_with(|| {
                b.confidence
                    .partial_cmp(&a.confidence)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    if findings.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No review findings loaded",
            "Open a PR and run a private review, then return here to inspect quality signals.",
            None,
        );
    }
    for finding in findings.iter().take(20) {
        components::panel(tokens).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                components::severity_badge(ui, tokens, finding.severity);
                components::badge(
                    ui,
                    tokens,
                    &format!("{}% confidence", (finding.confidence * 100.0) as i64),
                    tokens.text_muted,
                );
                ui.label(
                    RichText::new(&finding.title)
                        .size(12.0)
                        .strong()
                        .color(tokens.text),
                );
            });
            if let Some(path) = &finding.path {
                ui.label(
                    RichText::new(format!(
                        "{}:{}",
                        path,
                        finding.diff_line.map(|l| l.to_string()).unwrap_or_default()
                    ))
                    .monospace()
                    .size(10.0)
                    .color(tokens.info),
                );
            }
        });
        ui.add_space(4.0);
    }
    let _ = (service, runtime, tx);
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Info => 0,
        Severity::Low => 1,
        Severity::Medium => 2,
        Severity::High => 3,
        Severity::Critical => 4,
    }
}

pub fn security_coverage_label(
    state: SecurityState,
    tokens: &Tokens,
) -> (eframe::egui::Color32, &'static str) {
    match state {
        SecurityState::NotChecked => (tokens.text_faint, "Not checked"),
        SecurityState::Unavailable => (tokens.warning, "Unavailable"),
        SecurityState::NoFindingsReturned => (tokens.success, "No findings returned"),
        SecurityState::FindingsPresent => (tokens.danger, "Findings present"),
    }
}

/// Empty evidence summary distinguishes "no findings returned" from missing or
/// unavailable coverage for every repository.
pub fn security_evidence_summary(health: &[gitpilot_core::RepositoryHealth]) -> String {
    if health.is_empty() {
        return "No repository coverage is cached; security status is unavailable, not clean."
            .to_string();
    }
    let no_findings = health
        .iter()
        .filter(|row| row.security_state == SecurityState::NoFindingsReturned)
        .count();
    let unavailable = health
        .iter()
        .filter(|row| row.security_state == SecurityState::Unavailable)
        .count();
    let not_checked = health
        .iter()
        .filter(|row| row.security_state == SecurityState::NotChecked)
        .count();
    let findings = health
        .iter()
        .filter(|row| row.security_state == SecurityState::FindingsPresent)
        .count();
    format!(
        "Coverage: {no_findings} checked with no findings · {findings} with findings · {unavailable} unavailable · {not_checked} not checked. Empty evidence is not proof of safety."
    )
}

#[cfg(test)]
mod secondary_ui_tests {
    use super::*;
    use gitpilot_core::RepositoryHealth;

    fn health(state: SecurityState) -> RepositoryHealth {
        RepositoryHealth {
            repository_id: "repo".into(),
            name: "acme/app".into(),
            open_prs: 0,
            review_backlog: 0,
            failing_checks: 0,
            stale_work: 0,
            open_issues: 0,
            milestone_completion: None,
            health_score: None,
            security_state: state,
            last_synced_at: None,
        }
    }

    #[test]
    fn secondary_ui_all_four_security_coverage_states_are_explicit() {
        let tokens = Tokens::dark();
        let labels: Vec<&str> = [
            SecurityState::NotChecked,
            SecurityState::Unavailable,
            SecurityState::NoFindingsReturned,
            SecurityState::FindingsPresent,
        ]
        .into_iter()
        .map(|state| security_coverage_label(state, &tokens).1)
        .collect();
        assert_eq!(
            labels,
            vec![
                "Not checked",
                "Unavailable",
                "No findings returned",
                "Findings present"
            ]
        );
        let summary = security_evidence_summary(&[health(SecurityState::Unavailable)]);
        assert!(summary.contains("1 unavailable"));
        assert!(summary.contains("not proof of safety"));
        assert!(!summary.contains("clean"));
    }

    #[test]
    fn secondary_ui_empty_security_evidence_is_unavailable_not_clean() {
        let summary = security_evidence_summary(&[]);
        assert!(summary.contains("unavailable"));
        assert!(summary.contains("not clean"));
        let summary = security_evidence_summary(&[health(SecurityState::NotChecked)]);
        assert!(summary.contains("1 not checked"));
        let summary = security_evidence_summary(&[health(SecurityState::NoFindingsReturned)]);
        assert!(summary.contains("1 checked with no findings"));
    }
}
