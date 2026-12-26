use crate::icons::{self, Icon};
use crate::theme::Tokens;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use gitpilot_core::{DataOrigin, EvidenceKind, ReviewState, Severity};

pub fn panel(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(tokens.card_radius()))
        .inner_margin(Margin::same((12.0 * tokens.scale) as i8))
}

pub fn inset(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.raised)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same((10.0 * tokens.scale) as i8))
}

pub fn section_header(ui: &mut Ui, tokens: &Tokens, title: &str, subtitle: Option<&str>) {
    ui.label(
        RichText::new(title)
            .size(tokens.headline())
            .strong()
            .color(tokens.text),
    );
    if let Some(subtitle) = subtitle {
        ui.label(
            RichText::new(subtitle)
                .size(tokens.meta())
                .color(tokens.text_muted),
        );
    }
    ui.add_space(6.0 * tokens.scale);
}

pub fn page_header(
    ui: &mut Ui,
    tokens: &Tokens,
    title: &str,
    subtitle: &str,
    right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .size(tokens.page())
                    .strong()
                    .color(tokens.text),
            );
            if !subtitle.is_empty() {
                ui.label(
                    RichText::new(subtitle)
                        .size(tokens.meta())
                        .color(tokens.text_muted),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(10.0 * tokens.scale);
}

/// Paint a two-point focus ring that is visually distinct from selection.
pub fn paint_focus_ring(ui: &Ui, response: &egui::Response, tokens: &Tokens) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0 * tokens.scale),
            CornerRadius::same(tokens.control_radius() + 2),
            tokens.focus_stroke(),
            StrokeKind::Outside,
        );
    }
}

/// Labelled secondary button with consistent hit height, focus ring and
/// semantic widget name.
pub fn button(ui: &mut Ui, tokens: &Tokens, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), tokens.font_small(), tokens.text);
    let width = galley.size().x + 22.0 * tokens.scale;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(48.0), tokens.hit_height()),
        Sense::click(),
    );
    let hovered = response.hovered();
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(tokens.control_radius()),
        if hovered { tokens.hover } else { tokens.raised },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(tokens.control_radius()),
        tokens.control_stroke(),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, tokens.text);
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response
}

/// Warm-orange primary action with dark ink and explicit accessible name.
pub fn primary_button(ui: &mut Ui, tokens: &Tokens, label: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), tokens.font_small(), tokens.on_action);
    let width = galley.size().x + 28.0 * tokens.scale;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(64.0), tokens.hit_height() + 2.0),
        Sense::click(),
    );
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(tokens.control_radius()),
        if response.hovered() {
            Color32::from_rgb(255, 172, 124)
        } else {
            tokens.action
        },
    );
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        tokens.on_action,
    );
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response
}

/// Borderless text button that keeps a full target height.
pub fn text_button(ui: &mut Ui, tokens: &Tokens, label: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), tokens.font_small(), tokens.text_muted);
    let width = galley.size().x + 12.0 * tokens.scale;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(32.0), tokens.hit_height()),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.control_radius()),
            tokens.hover,
        );
    }
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if response.hovered() {
            tokens.text
        } else {
            tokens.text_muted
        },
    );
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response
}

/// Square icon button with a text alternative exposed as its accessible name.
pub fn icon_button(
    ui: &mut Ui,
    tokens: &Tokens,
    icon: Icon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let size = Vec2::splat(tokens.hit_height().max(32.0 * tokens.scale));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.control_radius()),
            if selected {
                tokens.selection
            } else {
                tokens.hover
            },
        );
    }
    let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(18.0 * tokens.scale));
    icons::paint(
        ui.painter(),
        icon_rect,
        icon,
        if selected {
            tokens.accent
        } else {
            tokens.text_muted
        },
    );
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, label)
    });
    response
}

pub fn badge(ui: &mut Ui, tokens: &Tokens, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), tokens.font_meta(), color);
    let size = Vec2::new(
        galley.size().x + 12.0 * tokens.scale,
        (20.0 * tokens.scale).max(galley.size().y + 4.0),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), tokens.raised);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.4, color);
}

pub fn status_with_icon(ui: &mut Ui, tokens: &Tokens, icon: Icon, label: &str, color: Color32) {
    ui.horizontal(|ui| {
        icons::draw(ui, icon, 16.0 * tokens.scale, color);
        ui.label(RichText::new(label).size(tokens.small()).color(color));
    });
}

pub fn review_badge(ui: &mut Ui, tokens: &Tokens, state: ReviewState) {
    let (label, icon, color) = match state {
        ReviewState::Approved => ("approved", Icon::Ok, tokens.success),
        ReviewState::ChangesRequested => ("changes requested", Icon::Review, tokens.danger),
        ReviewState::Pending => ("review pending", Icon::Wait, tokens.warning),
        ReviewState::None => ("no human review", Icon::Circle, tokens.text_muted),
    };
    ui.horizontal(|ui| {
        icons::draw(ui, icon, 15.0 * tokens.scale, color);
        ui.label(RichText::new(label).size(tokens.meta()).color(color));
    });
}

pub fn evidence_chip(ui: &mut Ui, tokens: &Tokens, kind: EvidenceKind, label: Option<&str>) {
    let (default_label, color) = match kind {
        EvidenceKind::Observed => ("observed", tokens.success),
        EvidenceKind::Derived => ("derived", tokens.info),
        EvidenceKind::Inference => ("AI inference", tokens.warning),
        EvidenceKind::Recommendation => ("recommendation", tokens.accent),
        EvidenceKind::Unavailable => ("unavailable", tokens.text_faint),
    };
    badge(ui, tokens, label.unwrap_or(default_label), color);
}

pub fn severity_badge(ui: &mut Ui, tokens: &Tokens, severity: Severity) {
    badge(ui, tokens, severity.label(), tokens.severity(severity));
}

pub fn origin_badge(ui: &mut Ui, tokens: &Tokens, origin: DataOrigin) {
    match origin {
        DataOrigin::Demo => badge(ui, tokens, "Demo data", tokens.warning),
        DataOrigin::GitHub => badge(ui, tokens, "Live GitHub", tokens.success),
        DataOrigin::LocalGit => badge(ui, tokens, "Local Git", tokens.info),
    }
}

pub fn label_origin(origin: &DataOrigin) -> &'static str {
    match origin {
        DataOrigin::Demo => "Demo data",
        DataOrigin::GitHub => "Live GitHub",
        DataOrigin::LocalGit => "Local Git",
    }
}

pub fn empty_state(
    ui: &mut Ui,
    tokens: &Tokens,
    title: &str,
    message: &str,
    action: Option<(&str, &mut bool)>,
) {
    panel(tokens).show(ui, |ui| {
        ui.set_min_height(120.0 * tokens.scale);
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.add_space(20.0 * tokens.scale);
            let icon_rect = egui::Rect::from_center_size(
                ui.cursor().center_top() + Vec2::new(0.0, 18.0 * tokens.scale),
                Vec2::splat(26.0 * tokens.scale),
            );
            icons::paint(ui.painter(), icon_rect, Icon::Inbox, tokens.text_faint);
            ui.add_space(32.0 * tokens.scale);
            ui.label(
                RichText::new(title)
                    .size(tokens.body())
                    .strong()
                    .color(tokens.text),
            );
            ui.label(
                RichText::new(message)
                    .size(tokens.meta())
                    .color(tokens.text_muted),
            );
            if let Some((label, clicked)) = action {
                ui.add_space(8.0 * tokens.scale);
                if primary_button(ui, tokens, label).clicked() {
                    *clicked = true;
                }
            }
        });
    });
}

pub fn error_banner(ui: &mut Ui, tokens: &Tokens, message: &str, retry: &mut bool) {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0_f32, tokens.danger))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same((10.0 * tokens.scale) as i8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                icons::draw(ui, Icon::Fail, 16.0 * tokens.scale, tokens.danger);
                ui.label(
                    RichText::new(message)
                        .size(tokens.meta())
                        .color(tokens.text),
                );
                if button(ui, tokens, "Retry").clicked() {
                    *retry = true;
                }
            });
        });
    ui.add_space(8.0);
}

pub fn loading(ui: &mut Ui, tokens: &Tokens, label: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(
            RichText::new(label)
                .size(tokens.meta())
                .color(tokens.text_muted),
        );
    });
}

pub fn kv(ui: &mut Ui, tokens: &Tokens, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(key)
                .size(tokens.micro())
                .color(tokens.text_faint),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .size(tokens.meta())
                    .color(tokens.text_muted),
            );
        });
    });
}

pub fn divider(ui: &mut Ui, tokens: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, tokens.border);
    ui.add_space(6.0 * tokens.scale);
}

pub fn tag(ui: &mut Ui, tokens: &Tokens, text: &str) {
    badge(ui, tokens, text, tokens.text_muted);
}

pub fn short_time(time: chrono::DateTime<chrono::Utc>) -> String {
    let now = chrono::Utc::now();
    let diff = now - time;
    if diff.num_minutes() < 1 {
        "just now".into()
    } else if diff.num_minutes() < 60 {
        format!("{}m ago", diff.num_minutes())
    } else if diff.num_hours() < 24 {
        format!("{}h ago", diff.num_hours())
    } else if diff.num_days() < 14 {
        format!("{}d ago", diff.num_days())
    } else {
        time.format("%b %d").to_string()
    }
}

pub fn modal_frame(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0_f32, tokens.border_strong))
        .corner_radius(CornerRadius::same(12))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(120),
        })
        .inner_margin(Margin::same((18.0 * tokens.scale) as i8))
}

/// Measured wrapping: lays out text with a real wrap width and returns both the
/// allocated response and size.
pub fn wrapped_text(
    ui: &mut Ui,
    tokens: &Tokens,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout(text.to_string(), font, color, max_width.max(24.0));
    let size = galley.size();
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    let _ = tokens;
    response
}

/// Cluster body with heading, meta and status icon used by queue and list rows.
#[allow(clippy::too_many_arguments)]
pub fn cluster_row(
    ui: &mut Ui,
    tokens: &Tokens,
    title: &str,
    meta: &str,
    trailing: &str,
    selected: bool,
    icon: Option<Icon>,
    icon_color: Color32,
    status_icon: Option<Icon>,
    status_color: Color32,
) -> egui::Response {
    let width = ui.available_width();
    let wrap = (width - 110.0 * tokens.scale).max(120.0);
    let title_galley =
        ui.painter()
            .layout(title.to_string(), tokens.font_body(), tokens.text, wrap);
    let meta_galley = ui.painter().layout(
        meta.to_string(),
        tokens.font_meta(),
        tokens.text_muted,
        wrap,
    );
    let height = (title_galley.size().y + meta_galley.size().y + 26.0 * tokens.scale)
        .max(tokens.hit_height() + 16.0 * tokens.scale);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.control_radius()),
            tokens.selection,
        );
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                rect.min,
                egui::pos2(rect.min.x + 3.0 * tokens.scale, rect.max.y),
            ),
            CornerRadius::same(2),
            tokens.action,
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.control_radius()),
            tokens.hover,
        );
    } else {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(tokens.control_radius()),
            Stroke::new(1.0_f32, tokens.border),
            StrokeKind::Inside,
        );
    }
    let mut x = rect.min.x + 14.0 * tokens.scale;
    if let Some(icon) = icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(x + 9.0 * tokens.scale, rect.center().y),
            Vec2::splat(18.0 * tokens.scale),
        );
        icons::paint(ui.painter(), icon_rect, icon, icon_color);
        x += 26.0 * tokens.scale;
    }
    let title_pos = egui::pos2(x, rect.min.y + 10.0 * tokens.scale);
    let meta_pos = egui::pos2(x, title_pos.y + title_galley.size().y + 4.0 * tokens.scale);
    ui.painter().galley(title_pos, title_galley, tokens.text);
    let mut meta_x = meta_pos.x;
    if let Some(status) = status_icon {
        let status_rect = egui::Rect::from_center_size(
            egui::pos2(meta_x + 7.0 * tokens.scale, meta_pos.y + 8.0 * tokens.scale),
            Vec2::splat(14.0 * tokens.scale),
        );
        icons::paint(ui.painter(), status_rect, status, status_color);
        meta_x += 20.0 * tokens.scale;
    }
    ui.painter().galley(
        egui::pos2(meta_x, meta_pos.y),
        meta_galley,
        tokens.text_muted,
    );
    if !trailing.is_empty() {
        ui.painter().text(
            egui::pos2(
                rect.max.x - 14.0 * tokens.scale,
                rect.min.y + 16.0 * tokens.scale,
            ),
            Align2::RIGHT_CENTER,
            trailing,
            tokens.font_meta(),
            tokens.text_faint,
        );
    }
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, title)
    });
    response
}

pub fn count_badge(ui: &mut Ui, tokens: &Tokens, icon: Icon, count: i64, label: &str) -> bool {
    let text = if count > 0 {
        format!("{count}")
    } else {
        String::new()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.clone(), tokens.font_meta(), tokens.accent);
    let width = 32.0 * tokens.scale
        + if text.is_empty() {
            0.0
        } else {
            galley.size().x + 6.0
        };
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(32.0 * tokens.scale), tokens.hit_height()),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.control_radius()),
            tokens.hover,
        );
    }
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.min.x + 16.0 * tokens.scale, rect.center().y),
            Vec2::splat(17.0 * tokens.scale),
        ),
        icon,
        tokens.text_muted,
    );
    if !text.is_empty() {
        ui.painter().galley(
            egui::pos2(
                rect.min.x + 28.0 * tokens.scale,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            tokens.accent,
        );
    }
    paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    let accessible = if count > 0 {
        format!("{label}, {count} unread")
    } else {
        label.to_string()
    };
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &accessible));
    response.clicked()
}

/// Bounds used by `centered_modal`; scrolling begins within this rectangle so
/// footer actions and confirmations remain reachable at minimum size/scale.
pub fn modal_bounds(screen: egui::Rect, tokens: &Tokens, width: f32) -> egui::Rect {
    let max_width = (screen.width() - 40.0 * tokens.scale).max(320.0);
    let width = width.min(max_width);
    let max_height = (screen.height() - 48.0 * tokens.scale).max(260.0);
    egui::Rect::from_center_size(screen.center(), egui::vec2(width, max_height))
}

pub fn centered_modal<R>(
    ctx: &egui::Context,
    tokens: &Tokens,
    width: f32,
    content: impl FnOnce(&mut Ui) -> R,
) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("modal_backdrop"))
        .fixed_pos(egui::pos2(screen.min.x, screen.min.y))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.painter().rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(6, 8, 12, if tokens.dark { 136 } else { 72 }),
            );
        });
    let bounds = modal_bounds(screen, tokens, width);
    let width = bounds.width();
    let max_height = bounds.height();
    let inner_width = (width - 36.0 * tokens.scale).max(240.0);
    let inner_max_height = (max_height - 36.0 * tokens.scale).max(180.0);
    let modal_height = inner_max_height.min(520.0 * tokens.scale);
    egui::Area::new(egui::Id::new("centered_modal_layer"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            modal_frame(tokens).show(ui, |ui| {
                ui.set_min_width(inner_width);
                ui.set_max_width(inner_width);
                ui.set_min_height(modal_height);
                egui::ScrollArea::vertical()
                    .id_salt("centered_modal_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .max_height(modal_height)
                    .show(ui, |ui| {
                        content(ui);
                    });
            });
        });
}
