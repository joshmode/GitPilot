use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};

use crate::layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

/// Opaque color and metric tokens. Alpha-blended decorations are avoided so
/// fills stay predictable on both themes; where transparency is needed callers
/// use `from_rgba_unmultiplied` with unscaled channels.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Tokens {
    pub dark: bool,
    pub scale: f32,
    pub compact: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    /// Text/selection orange (deeper on light for small text contrast).
    pub accent: Color32,
    /// Primary action fill (warm orange with dark ink on both themes).
    pub action: Color32,
    pub on_action: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub lavender: Color32,
    pub selection: Color32,
    pub hover: Color32,
}

#[allow(dead_code)]
impl Tokens {
    pub fn dark() -> Self {
        Self {
            dark: true,
            scale: 1.0,
            compact: false,
            bg: Color32::from_rgb(23, 25, 29),      // #17191d
            sidebar: Color32::from_rgb(17, 19, 23), // #111317
            surface: Color32::from_rgb(27, 30, 35), // #1b1e23
            raised: Color32::from_rgb(34, 38, 44),  // #22262c
            border: Color32::from_rgb(48, 52, 59),  // #30343b
            border_strong: Color32::from_rgb(107, 116, 130),
            text: Color32::from_rgb(242, 243, 245), // #f2f3f5
            text_muted: Color32::from_rgb(182, 188, 198), // #b6bcc6
            text_faint: Color32::from_rgb(153, 159, 172), // #999fac
            accent: Color32::from_rgb(255, 152, 95), // #ff985f
            action: Color32::from_rgb(255, 152, 95),
            on_action: Color32::from_rgb(39, 21, 8),
            accent_soft: Color32::from_rgb(52, 41, 33), // #342921
            success: Color32::from_rgb(109, 215, 172),  // #6dd7ac
            warning: Color32::from_rgb(235, 190, 101),  // #ebbe65
            danger: Color32::from_rgb(255, 133, 136),   // #ff8588
            info: Color32::from_rgb(140, 183, 255),     // #8cb7ff
            lavender: Color32::from_rgb(186, 171, 255), // #baabff
            selection: Color32::from_rgb(52, 41, 33),
            hover: Color32::from_rgb(36, 40, 47),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            scale: 1.0,
            compact: false,
            bg: Color32::from_rgb(255, 255, 255),      // #ffffff
            sidebar: Color32::from_rgb(245, 246, 248), // #f5f6f8
            surface: Color32::from_rgb(250, 251, 252), // #fafbfc
            raised: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(220, 224, 230), // #dce0e6
            border_strong: Color32::from_rgb(124, 133, 148),
            text: Color32::from_rgb(27, 32, 42),       // #1b202a
            text_muted: Color32::from_rgb(71, 82, 99), // #475263
            text_faint: Color32::from_rgb(96, 107, 123), // #606b7b
            accent: Color32::from_rgb(171, 69, 15),    // #ab450f
            action: Color32::from_rgb(255, 152, 95),
            on_action: Color32::from_rgb(39, 21, 8),
            accent_soft: Color32::from_rgb(255, 240, 230), // #fff0e6
            success: Color32::from_rgb(18, 115, 84),       // #127354
            warning: Color32::from_rgb(148, 97, 3),        // #946103
            danger: Color32::from_rgb(181, 39, 62),        // #b5273e
            info: Color32::from_rgb(41, 91, 174),          // #295bae
            lavender: Color32::from_rgb(105, 74, 177),     // #694ab1
            selection: Color32::from_rgb(255, 240, 230),
            hover: Color32::from_rgb(238, 241, 245),
        }
    }

    pub fn for_theme(theme: Theme, scale: f32, density: &str) -> Self {
        let mut tokens = match theme {
            Theme::Dark => Self::dark(),
            Theme::Light => Self::light(),
        };
        tokens.scale = if scale.is_finite() {
            scale.clamp(0.8, 1.4)
        } else {
            1.0
        };
        tokens.compact = density == "compact";
        tokens
    }

    // Scaled type roles (default scale: 24 page, 18–20 detail, 14 body,
    // 12–13 metadata).
    pub fn page(&self) -> f32 {
        24.0 * self.scale
    }
    pub fn detail(&self) -> f32 {
        19.0 * self.scale
    }
    pub fn body(&self) -> f32 {
        14.0 * self.scale
    }
    pub fn small(&self) -> f32 {
        13.0 * self.scale
    }
    pub fn meta(&self) -> f32 {
        12.5 * self.scale
    }
    pub fn micro(&self) -> f32 {
        11.5 * self.scale
    }
    pub fn code(&self) -> f32 {
        12.5 * self.scale
    }
    pub fn headline(&self) -> f32 {
        15.0 * self.scale
    }

    pub fn font_page(&self) -> FontId {
        FontId::new(self.page(), FontFamily::Proportional)
    }
    pub fn font_detail(&self) -> FontId {
        FontId::new(self.detail(), FontFamily::Proportional)
    }
    pub fn font_body(&self) -> FontId {
        FontId::new(self.body(), FontFamily::Proportional)
    }
    pub fn font_small(&self) -> FontId {
        FontId::new(self.small(), FontFamily::Proportional)
    }
    pub fn font_meta(&self) -> FontId {
        FontId::new(self.meta(), FontFamily::Proportional)
    }
    pub fn font_code(&self) -> FontId {
        FontId::new(self.code(), FontFamily::Monospace)
    }

    pub fn hit_height(&self) -> f32 {
        layout::hit_height(self.scale, self.compact)
    }
    pub fn control_radius(&self) -> u8 {
        7
    }
    pub fn card_radius(&self) -> u8 {
        9
    }
    pub fn spacing_unit(&self) -> f32 {
        4.0 * self.scale
    }
    pub fn focus_stroke(&self) -> Stroke {
        Stroke::new(2.0 * self.scale, self.accent)
    }
    pub fn control_stroke(&self) -> Stroke {
        Stroke::new(1.0_f32, self.border_strong)
    }

    pub fn severity(&self, severity: gitpilot_core::Severity) -> Color32 {
        match severity {
            gitpilot_core::Severity::Info => self.info,
            gitpilot_core::Severity::Low => self.text_muted,
            gitpilot_core::Severity::Medium => self.warning,
            gitpilot_core::Severity::High | gitpilot_core::Severity::Critical => self.danger,
        }
    }

    pub fn check(&self, state: gitpilot_core::CheckState) -> Color32 {
        match state {
            gitpilot_core::CheckState::Success => self.success,
            gitpilot_core::CheckState::Failure => self.danger,
            gitpilot_core::CheckState::Pending => self.warning,
            gitpilot_core::CheckState::Neutral => self.info,
            gitpilot_core::CheckState::Missing => self.text_faint,
        }
    }
}

#[allow(dead_code)]
pub fn relative_luminance(color: Color32) -> f64 {
    let channel = |value: u8| {
        let c = f64::from(value) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

#[allow(dead_code)]
pub fn contrast_ratio(foreground: Color32, background: Color32) -> f64 {
    let left = relative_luminance(foreground);
    let right = relative_luminance(background);
    let (lighter, darker) = if left >= right {
        (left, right)
    } else {
        (right, left)
    };
    (lighter + 0.05) / (darker + 0.05)
}

pub fn install(ctx: &egui::Context, theme: Theme, scale: f32, density: &str) {
    let tokens = Tokens::for_theme(theme, scale, density);
    let mut style = (*ctx.style()).clone();
    style.visuals = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    style.visuals.override_text_color = Some(tokens.text);
    style.visuals.panel_fill = tokens.bg;
    style.visuals.window_fill = tokens.surface;
    style.visuals.extreme_bg_color = tokens.sidebar;
    style.visuals.faint_bg_color = tokens.raised;
    style.visuals.widgets.noninteractive.bg_fill = tokens.surface;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, tokens.border);
    style.visuals.widgets.inactive.bg_fill = tokens.raised;
    style.visuals.widgets.inactive.bg_stroke = tokens.control_stroke();
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, tokens.text_muted);
    style.visuals.widgets.hovered.bg_fill = tokens.hover;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, tokens.border_strong);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    style.visuals.widgets.active.bg_fill = tokens.selection;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, tokens.accent);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    style.visuals.selection.bg_fill = tokens.selection;
    style.visuals.selection.stroke = tokens.focus_stroke();
    style.visuals.window_stroke = Stroke::new(1.0_f32, tokens.border_strong);
    style.visuals.window_corner_radius = CornerRadius::same(10);
    style.visuals.menu_corner_radius = CornerRadius::same(8);
    let body = tokens.body();
    style.text_styles = [
        (TextStyle::Heading, tokens.font_page()),
        (TextStyle::Body, tokens.font_body()),
        (TextStyle::Monospace, tokens.font_code()),
        (TextStyle::Button, tokens.font_body()),
        (TextStyle::Small, tokens.font_small()),
    ]
    .into();
    let gap = if tokens.compact { 4.0 } else { 8.0 } * tokens.scale;
    style.spacing.item_spacing = egui::vec2(8.0 * tokens.scale, gap);
    style.spacing.button_padding = egui::vec2(
        10.0 * tokens.scale,
        if tokens.compact { 4.0 } else { 6.0 } * tokens.scale,
    );
    style.spacing.interact_size.y = tokens.hit_height();
    style.spacing.interact_size.x = 32.0 * tokens.scale;
    style.spacing.scroll.bar_width = 8.0 * tokens.scale;
    let _ = body;
    ctx.set_style(style);
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    #[test]
    fn shell_theme_contrast_targets_both_themes() {
        for tokens in [Tokens::dark(), Tokens::light()] {
            for (label, color) in [
                ("text", tokens.text),
                ("muted", tokens.text_muted),
                ("faint", tokens.text_faint),
                ("accent", tokens.accent),
            ] {
                let ratio = contrast_ratio(color, tokens.bg);
                assert!(
                    ratio >= 4.5,
                    "{label} contrast {ratio:.2} on canvas in {:?}",
                    tokens.dark
                );
            }
            let border_ratio = contrast_ratio(tokens.border_strong, tokens.raised);
            assert!(
                border_ratio >= 3.0,
                "control boundary contrast {border_ratio:.2}"
            );
            let focus_ratio = contrast_ratio(tokens.accent, tokens.bg);
            assert!(focus_ratio >= 3.0, "focus contrast {focus_ratio:.2}");
            let action_ratio = contrast_ratio(tokens.on_action, tokens.action);
            assert!(
                action_ratio >= 4.5,
                "action button contrast {action_ratio:.2}"
            );
            // Tinted filling uses opaque surfaces, never RGB channels passed
            // into the premultiplied constructor.
            assert_eq!(tokens.accent_soft.a(), 255);
            assert_eq!(tokens.selection.a(), 255);
        }
    }

    #[test]
    fn shell_type_and_hit_sizes_scale_together() {
        let normal = Tokens::for_theme(Theme::Dark, 1.0, "comfortable");
        let large = Tokens::for_theme(Theme::Dark, 1.4, "compact");
        assert_eq!(normal.page(), 24.0);
        assert_eq!(normal.body(), 14.0);
        assert_eq!(normal.meta(), 12.5);
        assert_eq!(normal.hit_height(), 32.0);
        assert!((large.page() - 33.6).abs() < 0.01);
        assert!((large.hit_height() - 28.0 * 1.4).abs() < 0.01);
        assert_eq!(large.control_radius(), 7);
    }
}
