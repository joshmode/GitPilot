//! Responsive shell geometry. All widths are in logical egui points and scale
//! with the configured UI font scale so painted text and hit regions move
//! together.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panes {
    /// Width of the left navigation rail.
    pub rail: f32,
    /// Width of the side inspector when it fits beside the queue, otherwise
    /// `None` because detail opens in place as a separate pane.
    pub inspector: Option<f32>,
    /// Remaining content width after rail and optional inspector.
    pub content: f32,
    /// True when the rail auto-collapsed or was manually collapsed.
    pub collapsed: bool,
    /// True when detail must replace the list as a separate pane with Back.
    pub separate_detail: bool,
}

pub const RAIL_WIDTH: f32 = 216.0;
pub const RAIL_COLLAPSED: f32 = 56.0;
pub const HEADER_HEIGHT: f32 = 56.0;
pub const INSPECTOR_MIN: f32 = 360.0;
pub const INSPECTOR_MAX: f32 = 400.0;
pub const AUTO_COLLAPSE_BELOW: f32 = 1200.0;
pub const MIN_CONTENT_BEFORE_DETAIL: f32 = 600.0;

/// Compute rail, content and inspector geometry.
///
/// - The rail auto-collapses below 1200 pt unless `rail_override` is supplied.
/// - The inspector prefers 360–400 scaled points (about 29% of the window).
/// - If the remaining queue width would fall below 600 scaled points, the
///   inspector is omitted and detail opens in place (`separate_detail`).
pub fn panes(width: f32, scale: f32, rail_override: Option<bool>) -> Panes {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.8, 1.4)
    } else {
        1.0
    };
    let collapsed = rail_override.unwrap_or(width < AUTO_COLLAPSE_BELOW);
    let rail = if collapsed {
        RAIL_COLLAPSED
    } else {
        RAIL_WIDTH
    } * scale;
    let desired_inspector = (width * 0.29).clamp(INSPECTOR_MIN * scale, INSPECTOR_MAX * scale);
    let remaining = width - rail - desired_inspector;
    let (inspector, separate_detail) = if remaining < MIN_CONTENT_BEFORE_DETAIL * scale {
        (None, true)
    } else {
        (Some(desired_inspector), false)
    };
    let content = (width - rail - inspector.unwrap_or(0.0)).max(0.0);
    Panes {
        rail,
        inspector,
        content,
        collapsed,
        separate_detail,
    }
}

/// Compact hit target size on 4 pt grid: 32 normal, 28 compact.
pub fn hit_height(scale: f32, compact: bool) -> f32 {
    (if compact { 28.0 } else { 32.0 }) * scale.clamp(0.8, 1.4)
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    #[test]
    fn shell_layout_at_reference_and_minimum_widths() {
        let wide = panes(1440.0, 1.0, None);
        assert!(!wide.collapsed);
        assert_eq!(wide.rail, 216.0);
        assert_eq!(wide.inspector, Some(400.0));
        assert!(wide.content >= 600.0);
        assert!(!wide.separate_detail);

        let laptop = panes(1060.0, 1.0, None);
        assert!(laptop.collapsed);
        assert_eq!(laptop.rail, 56.0);
        assert!(laptop.inspector.is_some());
        assert!(laptop.content >= 600.0);

        let scaled = panes(1060.0, 1.4, None);
        assert!(scaled.collapsed);
        assert!((scaled.rail - 56.0 * 1.4).abs() < 0.01);
        assert!(scaled.separate_detail);
        assert!(scaled.inspector.is_none());
        assert!(scaled.content >= 600.0 * 1.4);
    }

    #[test]
    fn shell_layout_respects_manual_override_and_compact_sizing() {
        let expanded_narrow = panes(1080.0, 1.0, Some(false));
        assert!(!expanded_narrow.collapsed);
        assert_eq!(expanded_narrow.rail, 216.0);
        let collapsed_wide = panes(1600.0, 1.0, Some(true));
        assert!(collapsed_wide.collapsed);
        assert_eq!(collapsed_wide.rail, 56.0);
        assert_eq!(hit_height(1.0, false), 32.0);
        assert_eq!(hit_height(1.0, true), 28.0);
        assert_eq!(hit_height(1.4, false), 44.8);
    }
}
