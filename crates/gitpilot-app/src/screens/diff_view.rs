//! Review diff view: compact file chooser and code lines with real old/new
//! gutters from parsed hunks. Anchors only ever come from parsed line metadata,
//! never from visible row positions.

use crate::components;
use crate::icons::{self, Icon};
use crate::state::{DiffMode, UiEvent, UiState};
use crate::theme::Tokens;
use eframe::egui::{self, Align, Layout, RichText};
use gitpilot_core::{AppService, DiffFile, DiffLineKind, PrDetail};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub fn files_tab(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    detail: &PrDetail,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    let pr = &detail.pull_request;
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.diff_mode, DiffMode::Unified, "Unified");
        ui.selectable_value(&mut state.diff_mode, DiffMode::SideBySide, "Split");
        ui.checkbox(&mut state.diff_show_generated, "Show generated");
        ui.checkbox(&mut state.diff_ignore_whitespace, "Hide whitespace-only");
        ui.add(
            egui::TextEdit::singleline(&mut state.diff_search)
                .hint_text("Search diff")
                .desired_width(170.0 * tokens.scale),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} of {} cached",
                    detail.files.len(),
                    pr.changed_files.max(detail.files.len() as i64)
                ))
                .size(tokens.meta())
                .color(tokens.text_faint),
            );
        });
    });
    if pr.changed_files > detail.files.len() as i64 {
        ui.label(
            RichText::new(format!(
                "GitHub reports {} changed file(s); {} patch(es) are cached locally. Missing patches are not inferred.",
                pr.changed_files,
                detail.files.len()
            ))
            .size(tokens.micro())
            .color(tokens.warning),
        );
    }
    let files: Vec<&DiffFile> = detail
        .files
        .iter()
        .filter(|file| state.diff_show_generated || !file.generated)
        .filter(|file| {
            state.diff_search.trim().is_empty()
                || file
                    .path
                    .to_ascii_lowercase()
                    .contains(&state.diff_search.trim().to_ascii_lowercase())
                || file.hunks.iter().any(|hunk| {
                    hunk.lines.iter().any(|line| {
                        line.content
                            .to_ascii_lowercase()
                            .contains(&state.diff_search.trim().to_ascii_lowercase())
                    })
                })
        })
        .collect();
    if detail.files.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No cached diff",
            "Synchronize this pull request to load file patches. Large files may be omitted by the GitHub API.",
            None,
        );
        return;
    }
    if detail.files.len() > 300 {
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Large change: {} cached files. Files render by selection; patches beyond the GitHub API limit remain unavailable.",
                    detail.files.len()
                ))
                .size(tokens.micro())
                .color(tokens.warning),
            );
        });
        ui.add_space(4.0 * tokens.scale);
    }
    if files.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "No files match",
            "Clear the file search or enable generated files.",
            None,
        );
        return;
    }
    let selected = state
        .diff_file
        .clone()
        .filter(|path| files.iter().any(|file| &file.path == path))
        .or_else(|| files.first().map(|file| file.path.clone()));
    state.diff_file = selected.clone();
    let wide_file_grid = ui.available_width() >= 760.0 * tokens.scale;
    if wide_file_grid {
        egui::ScrollArea::vertical()
            .id_salt("files_diff_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let chooser_width = (232.0 * tokens.scale).min(ui.available_width() * 0.34);
                    ui.allocate_ui_with_layout(
                        egui::vec2(chooser_width, ui.available_height()),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            file_chooser(
                                ui,
                                tokens,
                                state,
                                detail,
                                service,
                                runtime,
                                tx,
                                &files,
                                selected.as_deref(),
                                true,
                            );
                        },
                    );
                    ui.add_space(16.0 * tokens.scale);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), ui.available_height()),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            if let Some(file) = selected
                                .as_deref()
                                .and_then(|path| files.iter().find(|file| file.path == path))
                            {
                                diff_pane(ui, tokens, state, detail, file, service, runtime, tx);
                            }
                        },
                    );
                });
            });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("files_diff_narrow_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                file_chooser(
                    ui,
                    tokens,
                    state,
                    detail,
                    service,
                    runtime,
                    tx,
                    &files,
                    selected.as_deref(),
                    false,
                );
                ui.add_space(8.0 * tokens.scale);
                if let Some(file) = selected
                    .as_deref()
                    .and_then(|path| files.iter().find(|file| file.path == path))
                {
                    diff_pane(ui, tokens, state, detail, file, service, runtime, tx);
                }
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn file_chooser(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    detail: &PrDetail,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
    files: &[&DiffFile],
    selected: Option<&str>,
    _wide: bool,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Files")
                .size(tokens.headline())
                .strong()
                .color(tokens.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} of {} cached",
                    detail.files.len(),
                    detail
                        .pull_request
                        .changed_files
                        .max(detail.files.len() as i64)
                ))
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
        });
    });
    egui::ScrollArea::vertical()
        .id_salt("diff_file_list")
        .max_height(if _wide {
            (ui.available_height() - 120.0 * tokens.scale).max(140.0)
        } else {
            180.0 * tokens.scale
        })
        .show(ui, |ui| {
            for file in files {
                let selected_file = selected == Some(file.path.as_str());
                let label = format!("{}  +{} −{}", file.path, file.additions, file.deletions);
                let response = ui.add(
                    egui::Button::new(RichText::new(label).size(tokens.meta()).color(
                        if selected_file {
                            tokens.text
                        } else {
                            tokens.text_muted
                        },
                    ))
                    .fill(if selected_file {
                        tokens.selection
                    } else {
                        tokens.surface
                    })
                    .stroke(if selected_file {
                        egui::Stroke::new(1.5_f32, tokens.accent)
                    } else {
                        egui::Stroke::new(1.0_f32, tokens.border)
                    })
                    .min_size(egui::vec2(ui.available_width(), tokens.hit_height())),
                );
                if response.clicked() {
                    state.diff_file = Some(file.path.clone());
                }
                if file.binary {
                    ui.label(
                        RichText::new("binary · not rendered")
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                    );
                }
                if file.generated {
                    ui.label(
                        RichText::new("generated")
                            .size(tokens.micro())
                            .color(tokens.text_faint),
                    );
                }
            }
        });
    let _ = (detail, service, runtime, tx);
}

#[allow(clippy::too_many_arguments)]
fn diff_pane(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    detail: &PrDetail,
    file: &DiffFile,
    service: &Arc<AppService>,
    runtime: &tokio::runtime::Handle,
    tx: &UnboundedSender<UiEvent>,
) {
    components::inset(tokens).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            icons::draw(ui, Icon::File, 16.0 * tokens.scale, tokens.text_muted);
            ui.label(
                RichText::new(&file.path)
                    .monospace()
                    .size(tokens.meta())
                    .color(tokens.text),
            );
            ui.label(
                RichText::new(format!(
                    "{} · +{} −{} · {}",
                    file.status_label(),
                    file.additions,
                    file.deletions,
                    match state.diff_mode {
                        DiffMode::Unified => "Unified",
                        DiffMode::SideBySide => "Split",
                    }
                ))
                .size(tokens.micro())
                .color(tokens.text_faint),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if detail.pull_request.origin == gitpilot_core::DataOrigin::GitHub
                    && components::text_button(ui, tokens, "Inspect source").clicked()
                {
                    let path = file.path.clone();
                    let repository_id = detail.pull_request.repository_id.clone();
                    let base_sha = detail.pull_request.base_sha.clone();
                    state.source_preview = Some((path.clone(), "Loading…".into()));
                    let service = Arc::clone(service);
                    let tx = tx.clone();
                    runtime.spawn(async move {
                        match service
                            .repository_file(&repository_id, &path, &base_sha)
                            .await
                        {
                            Ok(content) => {
                                let _ = tx.send(UiEvent::RepositoryFile(content));
                            }
                            Err(error) => {
                                let _ = tx.send(UiEvent::Error(error.user_message()));
                            }
                        }
                    });
                }
            });
        });
    });
    if let Some((preview_path, content)) = &state.source_preview
        && preview_path == &file.path
    {
        egui::ScrollArea::both()
            .id_salt("source_preview")
            .max_height(160.0 * tokens.scale)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(content)
                        .monospace()
                        .size(tokens.micro())
                        .color(tokens.text_muted),
                );
            });
    }
    if file.binary {
        components::empty_state(
            ui,
            tokens,
            "Binary file",
            "This file has no text patch. Open it on GitHub for a trusted preview.",
            None,
        );
    } else if file.hunks.is_empty() {
        components::empty_state(
            ui,
            tokens,
            "Patch missing",
            "GitHub did not include a patch for this file. The file is still counted in the reported total.",
            None,
        );
    } else {
        render_diff(ui, tokens, state, file, state.diff_mode);
    }
    if let Some((path, line)) = ui.ctx().memory(|memory| {
        memory
            .data
            .get_temp::<(String, i64)>(egui::Id::new("review_comment_anchor"))
    }) && path == file.path
    {
        let key = crate::state::DraftKey {
            work_key: gitpilot_core::WorkKey::pr(
                &detail.pull_request.repository_id,
                &detail.pull_request.id,
            ),
            head_sha: detail.pull_request.head_sha.clone(),
        };
        let mut body = state
            .review_text_drafts
            .entry(key.clone())
            .or_default()
            .clone();
        components::inset(tokens).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Validated anchor: {path}:{line} (from parsed hunk at head {})",
                    detail
                        .pull_request
                        .head_sha
                        .chars()
                        .take(8)
                        .collect::<String>()
                ))
                .size(tokens.micro())
                .color(tokens.info),
            );
            ui.add(
                egui::TextEdit::multiline(&mut body)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("Private draft comment for this validated line"),
            );
            state.review_text_drafts.insert(key, body);
            ui.label(
                RichText::new("Drafts are private until you use Submit review.")
                    .size(tokens.micro())
                    .color(tokens.text_faint),
            );
        });
    }
}

pub fn render_diff(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    file: &DiffFile,
    mode: DiffMode,
) {
    let ignore_whitespace = state.diff_ignore_whitespace;
    let search = state.diff_search.to_ascii_lowercase();
    egui::Frame::new()
        .fill(tokens.sidebar)
        .stroke(egui::Stroke::new(1.0_f32, tokens.border))
        .corner_radius(tokens.card_radius())
        .show(ui, |ui| {
            for (hunk_index, hunk) in file.hunks.iter().enumerate() {
                if !search.is_empty()
                    && !hunk
                        .lines
                        .iter()
                        .any(|line| line.content.to_ascii_lowercase().contains(&search))
                {
                    continue;
                }
                let hunk_id = format!("{}:{hunk_index}", file.path);
                let collapsed = state.diff_collapsed_hunks.contains(&hunk_id);
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().max(420.0), 24.0 * tokens.scale),
                    egui::Sense::click(),
                );
                ui.painter().rect_filled(rect, 0.0, tokens.hover);
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 12.0 * tokens.scale, rect.center().y),
                        egui::Vec2::splat(13.0 * tokens.scale),
                    ),
                    if collapsed { Icon::Next } else { Icon::Down },
                    tokens.text_faint,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 24.0 * tokens.scale, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &hunk.header,
                    tokens.font_code(),
                    tokens.info,
                );
                if response.clicked() {
                    if collapsed {
                        state.diff_collapsed_hunks.remove(&hunk_id);
                    } else {
                        state.diff_collapsed_hunks.insert(hunk_id);
                    }
                }
                if collapsed {
                    continue;
                }
                let whitespace_only = if ignore_whitespace {
                    whitespace_only_changed_lines(&hunk.lines)
                } else {
                    std::collections::BTreeSet::new()
                };
                for (line_index, line) in hunk.lines.iter().enumerate() {
                    if whitespace_only.contains(&line_index) {
                        continue;
                    }
                    if !search.is_empty() && !line.content.to_ascii_lowercase().contains(&search) {
                        continue;
                    }
                    match mode {
                        DiffMode::Unified => unified_line(ui, tokens, state, file, line),
                        DiffMode::SideBySide => split_line(ui, tokens, state, file, line),
                    }
                }
            }
        });
    ui.label(
        RichText::new(
            "Line numbers come from parsed unified-diff hunks. Whitespace mode only hides unchanged pairs; it never relocates an anchor.",
        )
        .size(tokens.micro())
        .color(tokens.text_faint),
    );
}

fn line_colors(
    tokens: &Tokens,
    kind: DiffLineKind,
) -> (eframe::egui::Color32, eframe::egui::Color32) {
    match kind {
        DiffLineKind::Added => (
            tokens.success,
            eframe::egui::Color32::from_rgba_unmultiplied(40, 92, 74, 255),
        ),
        DiffLineKind::Removed => (
            tokens.danger,
            eframe::egui::Color32::from_rgba_unmultiplied(92, 44, 50, 255),
        ),
        DiffLineKind::Context => (tokens.text_muted, tokens.sidebar),
        DiffLineKind::Meta => (tokens.text_faint, tokens.sidebar),
    }
}

fn unified_line(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    file: &DiffFile,
    line: &gitpilot_core::DiffLine,
) {
    let _ = tokens;
    let (fg, bg) = line_colors(tokens, line.kind);
    let marker = match line.kind {
        DiffLineKind::Added => "+",
        DiffLineKind::Removed => "-",
        DiffLineKind::Context => " ",
        DiffLineKind::Meta => "\\",
    };
    let old = line.old_line.map(|n| n.to_string()).unwrap_or_default();
    let new = line.new_line.map(|n| n.to_string()).unwrap_or_default();
    let text = format!("{old:>4} {new:>4} {marker} {}", line.content);
    draw_diff_line(ui, tokens, state, file, line, text, fg, bg);
}

fn split_line(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    file: &DiffFile,
    line: &gitpilot_core::DiffLine,
) {
    let (fg, bg) = line_colors(tokens, line.kind);
    let old = line.old_line.map(|n| n.to_string()).unwrap_or_default();
    let new = line.new_line.map(|n| n.to_string()).unwrap_or_default();
    let text = match line.kind {
        DiffLineKind::Removed => {
            format!("{old:>4} │ {:<52} │ {:>4} │ {}", line.content, "", "")
        }
        DiffLineKind::Added => {
            format!("{:>4} │ {:<52} │ {new:>4} │ {}", "", "", line.content)
        }
        _ => format!(
            "{old:>4} │ {:<52} │ {new:>4} │ {}",
            line.content, line.content
        ),
    };
    draw_diff_line(ui, tokens, state, file, line, text, fg, bg);
}

#[allow(clippy::too_many_arguments)]
fn draw_diff_line(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    state: &mut UiState,
    file: &DiffFile,
    line: &gitpilot_core::DiffLine,
    text: String,
    fg: eframe::egui::Color32,
    bg: eframe::egui::Color32,
) {
    let _ = state;
    let galley = ui.painter().layout_no_wrap(text, tokens.font_code(), fg);
    let height = galley.size().y.max(22.0 * tokens.scale);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(420.0), height),
        egui::Sense::click(),
    );
    ui.painter().rect_filled(rect, 0.0, bg);
    ui.painter().galley(
        rect.left_top() + egui::vec2(6.0 * tokens.scale, 1.0),
        galley,
        fg,
    );
    let response = response.on_hover_text(format!(
        "old line {:?} · new line {:?}",
        line.old_line, line.new_line
    ));
    if response.secondary_clicked() {
        ui.ctx()
            .copy_text(format!("{}:{}", file.path, line.new_line.unwrap_or(0)));
    }
    if response.clicked()
        && let Some(new_line) = line.new_line
    {
        ui.ctx().memory_mut(|memory| {
            memory.data.insert_temp(
                egui::Id::new("review_comment_anchor"),
                (file.path.clone(), new_line),
            );
        });
    }
    let enabled = ui.is_enabled();
    let name = format!("{} line {}", file.path, line.new_line.unwrap_or(0));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &name));
}

pub fn whitespace_only_changed_lines(
    lines: &[gitpilot_core::DiffLine],
) -> std::collections::BTreeSet<usize> {
    let mut hidden = std::collections::BTreeSet::new();
    let mut index = 0;
    while index + 1 < lines.len() {
        if lines[index].kind == DiffLineKind::Removed
            && lines[index + 1].kind == DiffLineKind::Added
            && normalize_diff_whitespace(&lines[index].content)
                == normalize_diff_whitespace(&lines[index + 1].content)
        {
            hidden.insert(index);
            hidden.insert(index + 1);
            index += 2;
        } else {
            index += 1;
        }
    }
    hidden
}

fn normalize_diff_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

trait DiffFileLabel {
    fn status_label(&self) -> &'static str;
}

impl DiffFileLabel for DiffFile {
    fn status_label(&self) -> &'static str {
        match self.status {
            gitpilot_core::DiffStatus::Added => "Added",
            gitpilot_core::DiffStatus::Deleted => "Deleted",
            gitpilot_core::DiffStatus::Renamed => "Renamed",
            gitpilot_core::DiffStatus::Modified => "Modified",
        }
    }
}
