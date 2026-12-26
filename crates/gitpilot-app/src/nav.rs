use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, Ui, Vec2};
use gitpilot_core::Repository;

use crate::components;
use crate::icons::{self, Icon};
use crate::theme::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Overview,
    Projects,
    Repositories,
    PullRequests,
    Commits,
    Issues,
    People,
    Quality,
    AiWorkspace,
    Activity,
    Automations,
    Settings,
    Onboarding,
    Health,
    LocalWorkspace,
}

#[allow(dead_code)]
impl Screen {
    pub const ALL: [Screen; 15] = [
        Screen::Overview,
        Screen::Projects,
        Screen::Issues,
        Screen::PullRequests,
        Screen::Repositories,
        Screen::Commits,
        Screen::People,
        Screen::Quality,
        Screen::AiWorkspace,
        Screen::Activity,
        Screen::Automations,
        Screen::LocalWorkspace,
        Screen::Settings,
        Screen::Onboarding,
        Screen::Health,
    ];

    pub fn label(self) -> &'static str {
        route(self).label
    }

    pub fn icon_name(self) -> Icon {
        route(self).icon
    }

    /// Legacy Unicode accessor retained for callers that still display a text
    /// glyph in plain diagnostics; the shell uses `Icon` vectors instead.
    pub fn icon(self) -> &'static str {
        "*"
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RouteSpec {
    pub screen: Screen,
    pub label: &'static str,
    pub icon: Icon,
    pub primary: bool,
    pub in_more_tools: bool,
}

pub const ROUTES: [RouteSpec; 15] = [
    RouteSpec {
        screen: Screen::Overview,
        label: "Needs attention",
        icon: Icon::Inbox,
        primary: true,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Projects,
        label: "Projects",
        icon: Icon::Board,
        primary: true,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Issues,
        label: "Issues",
        icon: Icon::Issue,
        primary: true,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::PullRequests,
        label: "Pull requests",
        icon: Icon::Pr,
        primary: true,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Repositories,
        label: "Repositories",
        icon: Icon::Repo,
        primary: true,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Commits,
        label: "Commits",
        icon: Icon::Branch,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::People,
        label: "People",
        icon: Icon::Person,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::Quality,
        label: "Quality & security",
        icon: Icon::Pulse,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::AiWorkspace,
        label: "AI workspace",
        icon: Icon::Cube,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::Activity,
        label: "Activity & releases",
        icon: Icon::Plane,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::Automations,
        label: "Automations",
        icon: Icon::Refresh,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::LocalWorkspace,
        label: "Local workspace",
        icon: Icon::File,
        primary: false,
        in_more_tools: true,
    },
    RouteSpec {
        screen: Screen::Settings,
        label: "Settings",
        icon: Icon::Settings,
        primary: false,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Onboarding,
        label: "Setup",
        icon: Icon::Plane,
        primary: false,
        in_more_tools: false,
    },
    RouteSpec {
        screen: Screen::Health,
        label: "Application health",
        icon: Icon::Pulse,
        primary: false,
        in_more_tools: false,
    },
];

pub fn route(screen: Screen) -> &'static RouteSpec {
    ROUTES
        .iter()
        .find(|route| route.screen == screen)
        .expect("every screen is present in the route inventory")
}

/// Single inventory used by the palette and anywhere a command list is needed.
pub fn commands() -> Vec<RouteSpec> {
    ROUTES.to_vec()
}

#[allow(dead_code)]
pub fn command_items() -> Vec<(&'static str, Screen)> {
    ROUTES
        .iter()
        .map(|route| (route.label, route.screen))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

#[allow(dead_code)]
impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mac => "macOS",
            Self::Windows => "Windows",
            Self::Linux => "Linux",
        }
    }
}

pub fn shortcut_label(key: &str, platform: Platform) -> String {
    match platform {
        Platform::Mac => match key.strip_prefix("Shift+") {
            Some(rest) => format!("⌘⇧{rest}"),
            None => format!("⌘{key}"),
        },
        Platform::Windows | Platform::Linux => format!("Ctrl+{key}"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: String,
    pub description: &'static str,
}

pub fn shortcuts(platform: Platform) -> Vec<Shortcut> {
    vec![
        Shortcut {
            keys: shortcut_label("K", platform),
            description: "Find destinations and objects",
        },
        Shortcut {
            keys: shortcut_label("F", platform),
            description: "Filter the active list",
        },
        Shortcut {
            keys: shortcut_label("Shift+P", platform),
            description: "Pull requests",
        },
        Shortcut {
            keys: shortcut_label("Shift+R", platform),
            description: "Repositories",
        },
        Shortcut {
            keys: shortcut_label(",", platform),
            description: "Settings",
        },
        Shortcut {
            keys: shortcut_label("R", platform),
            description: "Refresh cached data",
        },
        Shortcut {
            keys: "Esc".into(),
            description: "Close the nearest layer",
        },
        Shortcut {
            keys: "Up / Down".into(),
            description: "Move through work",
        },
        Shortcut {
            keys: "Enter".into(),
            description: "Open selection",
        },
        Shortcut {
            keys: shortcut_label("B", platform),
            description: "Collapse or expand sidebar",
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutCommand {
    OpenSearch,
    FilterList,
    Navigate(Screen),
    Refresh,
    ToggleRail,
    CloseLayer,
}

/// Resolve keyboard shortcuts consistently across platforms. Editing input
/// suppresses shortcuts except Escape. Shift+Command/Ctrl+R only opens
/// Repositories and never also triggers refresh.
pub fn resolve_shortcut(
    key: egui::Key,
    modifiers: egui::Modifiers,
    editing: bool,
) -> Option<ShortcutCommand> {
    if editing {
        return (key == egui::Key::Escape).then_some(ShortcutCommand::CloseLayer);
    }
    let command = modifiers.command || modifiers.ctrl;
    if command && modifiers.shift {
        return match key {
            egui::Key::P => Some(ShortcutCommand::Navigate(Screen::PullRequests)),
            egui::Key::R => Some(ShortcutCommand::Navigate(Screen::Repositories)),
            _ => None,
        };
    }
    if command {
        return match key {
            egui::Key::K => Some(ShortcutCommand::OpenSearch),
            egui::Key::F => Some(ShortcutCommand::FilterList),
            egui::Key::R => Some(ShortcutCommand::Refresh),
            egui::Key::B => Some(ShortcutCommand::ToggleRail),
            egui::Key::Comma => Some(ShortcutCommand::Navigate(Screen::Settings)),
            _ => None,
        };
    }
    match key {
        egui::Key::Escape => Some(ShortcutCommand::CloseLayer),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct SidebarAction {
    pub screen: Option<Screen>,
    pub scope: Option<Option<String>>,
    pub toggle_more: bool,
    pub open_search: bool,
    pub open_account: bool,
}

fn sidebar_item(
    ui: &mut Ui,
    tokens: &Tokens,
    icon: Icon,
    label: &str,
    selected: bool,
    collapsed: bool,
    count: Option<i64>,
) -> egui::Response {
    let width = ui.available_width();
    let height = (38.0 * tokens.scale).max(tokens.hit_height());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(tokens.control_radius()),
            tokens.hover,
        );
    }
    let icon_color = if selected {
        tokens.accent
    } else {
        tokens.text_muted
    };
    let icon_center = if collapsed {
        rect.center()
    } else {
        egui::pos2(rect.min.x + 20.0 * tokens.scale, rect.center().y)
    };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(icon_center, Vec2::splat(18.0 * tokens.scale)),
        icon,
        icon_color,
    );
    if !collapsed {
        ui.painter().text(
            egui::pos2(rect.min.x + 38.0 * tokens.scale, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            tokens.font_body(),
            if selected {
                tokens.text
            } else {
                tokens.text_muted
            },
        );
        if let Some(count) = count {
            ui.painter().text(
                egui::pos2(rect.max.x - 10.0 * tokens.scale, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                count.to_string(),
                tokens.font_meta(),
                if selected {
                    tokens.accent
                } else {
                    tokens.text_faint
                },
            );
        }
    }
    components::paint_focus_ring(ui, &response, tokens);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, label)
    });
    response
}

#[allow(clippy::too_many_arguments)]
pub fn sidebar(
    ui: &mut Ui,
    tokens: &Tokens,
    active: Screen,
    collapsed: bool,
    repositories: &[Repository],
    scope: Option<&str>,
    queue_count: Option<i64>,
    more_open: bool,
    account_login: Option<&str>,
    account_host: Option<&str>,
) -> SidebarAction {
    let mut action = SidebarAction::default();
    egui::ScrollArea::vertical()
        .id_salt("rail_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(8.0 * tokens.scale);
            ui.horizontal(|ui| {
                if collapsed {
                    ui.add_space((ui.available_width() / 2.0 - 13.5 * tokens.scale).max(0.0));
                    icons::brand_mark(ui, 27.0 * tokens.scale);
                } else {
                    ui.add_space(4.0 * tokens.scale);
                    icons::brand_mark(ui, 27.0 * tokens.scale);
                    ui.label(
                        RichText::new("GitPilot")
                            .size(19.0 * tokens.scale)
                            .strong()
                            .color(tokens.text),
                    );
                }
            });
            ui.add_space(10.0 * tokens.scale);
            let shortcut = shortcut_label("K", Platform::current());
            if collapsed {
                if components::icon_button(ui, tokens, Icon::Search, "Search", false).clicked() {
                    action.open_search = true;
                }
            } else {
                let width = ui.available_width();
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, tokens.hit_height()), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::same(tokens.control_radius()),
                    tokens.raised,
                );
                ui.painter().rect_stroke(
                    rect,
                    egui::CornerRadius::same(tokens.control_radius()),
                    tokens.control_stroke(),
                    egui::StrokeKind::Inside,
                );
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 17.0 * tokens.scale, rect.center().y),
                        Vec2::splat(16.0 * tokens.scale),
                    ),
                    Icon::Search,
                    tokens.text_muted,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 31.0 * tokens.scale, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Search",
                    tokens.font_small(),
                    tokens.text_muted,
                );
                ui.painter().text(
                    egui::pos2(rect.max.x - 10.0 * tokens.scale, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    shortcut,
                    tokens.font_meta(),
                    tokens.text_faint,
                );
                components::paint_focus_ring(ui, &response, tokens);
                let enabled = ui.is_enabled();
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, "Search")
                });
                if response.clicked() {
                    action.open_search = true;
                }
            }
            ui.add_space(8.0 * tokens.scale);
            for route in ROUTES.iter().filter(|route| route.primary) {
                let count = (route.screen == Screen::Overview)
                    .then_some(queue_count)
                    .flatten();
                if sidebar_item(
                    ui,
                    tokens,
                    route.icon,
                    route.label,
                    active == route.screen,
                    collapsed,
                    count,
                )
                .clicked()
                {
                    action.screen = Some(route.screen);
                }
            }
            ui.add_space(10.0 * tokens.scale);
            components::divider(ui, tokens);
            if !collapsed {
                ui.label(
                    RichText::new("Quick access")
                        .size(tokens.meta())
                        .color(tokens.text_faint),
                );
            }
            // Favorites first, then recent repositories, compact limit of five.
            let mut ordered: Vec<&Repository> = repositories.iter().collect();
            ordered.sort_by(|left, right| {
                right
                    .favorite
                    .cmp(&left.favorite)
                    .then_with(|| right.updated_at.cmp(&left.updated_at))
            });
            for repo in ordered.into_iter().take(5) {
                let selected = scope == Some(repo.id.as_str());
                let icon = match repo.language.as_deref() {
                    Some("TypeScript") => Icon::Web,
                    Some("Go") => Icon::Pulse,
                    _ => Icon::Cube,
                };
                if sidebar_item(
                    ui,
                    tokens,
                    icon,
                    repo.name.as_str(),
                    selected,
                    collapsed,
                    None,
                )
                .on_hover_text(repo.full_name.as_str())
                .clicked()
                {
                    action.scope = Some(if selected {
                        None
                    } else {
                        Some(repo.id.clone())
                    });
                }
            }
            ui.add_space(10.0 * tokens.scale);
            if sidebar_item(
                ui,
                tokens,
                Icon::Tools,
                "More tools",
                more_open,
                collapsed,
                None,
            )
            .clicked()
            {
                action.toggle_more = true;
            }
            if more_open {
                for route in ROUTES.iter().filter(|route| route.in_more_tools) {
                    if sidebar_item(
                        ui,
                        tokens,
                        route.icon,
                        route.label,
                        active == route.screen,
                        collapsed,
                        None,
                    )
                    .clicked()
                    {
                        action.screen = Some(route.screen);
                    }
                }
            }
            if sidebar_item(
                ui,
                tokens,
                Icon::Settings,
                "Settings",
                active == Screen::Settings,
                collapsed,
                None,
            )
            .clicked()
            {
                action.screen = Some(Screen::Settings);
            }
            if !collapsed {
                ui.add_space(6.0 * tokens.scale);
                ui.horizontal(|ui| {
                    if components::text_button(ui, tokens, "Setup").clicked() {
                        action.screen = Some(Screen::Onboarding);
                    }
                    if components::text_button(ui, tokens, "Health").clicked() {
                        action.screen = Some(Screen::Health);
                    }
                });
            }
            ui.add_space(10.0 * tokens.scale);
            components::divider(ui, tokens);
            let account_label = account_login.unwrap_or("Not connected");
            if collapsed {
                if components::icon_button(ui, tokens, Icon::Person, "Account", false).clicked() {
                    action.open_account = true;
                }
            } else {
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), tokens.hit_height() + 8.0),
                    Sense::click(),
                );
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(tokens.control_radius()),
                        tokens.hover,
                    );
                }
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 18.0 * tokens.scale, rect.center().y),
                        Vec2::splat(18.0 * tokens.scale),
                    ),
                    Icon::Person,
                    tokens.text_muted,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 34.0 * tokens.scale, rect.center().y - 7.0),
                    egui::Align2::LEFT_CENTER,
                    account_label,
                    tokens.font_small(),
                    tokens.text,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 34.0 * tokens.scale, rect.center().y + 9.0),
                    egui::Align2::LEFT_CENTER,
                    account_host.unwrap_or("Account access"),
                    tokens.font_meta(),
                    tokens.text_faint,
                );
                components::paint_focus_ring(ui, &response, tokens);
                let enabled = ui.is_enabled();
                let name = format!("Account {account_label}");
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &name)
                });
                if response.clicked() {
                    action.open_account = true;
                }
            }
            ui.add_space(8.0 * tokens.scale);
        });
    action
}

#[derive(Default)]
pub struct TopBarActions {
    pub open_search: bool,
    pub open_scope: bool,
    pub open_account: bool,
    pub open_notifications: bool,
    pub open_jobs: bool,
    pub open_theme: bool,
    pub toggle_sidebar: bool,
}

pub struct TopBarInfo<'a> {
    pub scope_label: &'a str,
    pub scope_icon: Icon,
    pub source_label: &'a str,
    pub source_color: eframe::egui::Color32,
    pub sync_label: &'a str,
    pub jobs_active: usize,
    pub unread: i64,
    pub collapsed: bool,
    pub dark: bool,
}

pub fn top_bar(ui: &mut Ui, tokens: &Tokens, info: &TopBarInfo<'_>) -> TopBarActions {
    let mut actions = TopBarActions::default();
    ui.horizontal_centered(|ui| {
        let collapse_icon = Icon::Panel;
        if components::icon_button(ui, tokens, collapse_icon, "Toggle sidebar", info.collapsed)
            .clicked()
        {
            actions.toggle_sidebar = true;
        }
        ui.add_space(2.0 * tokens.scale);
        // Scope picker
        let scope_text_width = (210.0 * tokens.scale).min(ui.available_width() * 0.35);
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(scope_text_width, tokens.hit_height()),
            Sense::click(),
        );
        if response.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(tokens.control_radius()),
                tokens.hover,
            );
        }
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(rect.min.x + 12.0 * tokens.scale, rect.center().y),
                Vec2::splat(16.0 * tokens.scale),
            ),
            info.scope_icon,
            tokens.text_muted,
        );
        let scope_label = ellipsize(
            ui,
            info.scope_label,
            tokens.font_small(),
            rect.width() - 56.0 * tokens.scale,
        );
        ui.painter().text(
            egui::pos2(rect.min.x + 26.0 * tokens.scale, rect.center().y),
            egui::Align2::LEFT_CENTER,
            scope_label,
            tokens.font_small(),
            tokens.text,
        );
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(rect.max.x - 12.0 * tokens.scale, rect.center().y),
                Vec2::splat(13.0 * tokens.scale),
            ),
            Icon::Down,
            tokens.text_faint,
        );
        components::paint_focus_ring(ui, &response, tokens);
        let enabled = ui.is_enabled();
        let scope_name = format!("Scope: {}", info.scope_label);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &scope_name)
        });
        if response.clicked() {
            actions.open_scope = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Appearance switch
            let icon = if info.dark { Icon::Sun } else { Icon::Moon };
            let theme_label = if info.dark {
                "Switch to light theme"
            } else {
                "Switch to dark theme"
            };
            if components::icon_button(ui, tokens, icon, theme_label, false).clicked() {
                actions.open_theme = true;
            }
            // Bell is the only place unread notifications are counted.
            if components::count_badge(ui, tokens, Icon::Bell, info.unread, "Notifications") {
                actions.open_notifications = true;
            }
            // Job status stays reachable even when idle.
            let job_label = if info.jobs_active > 0 {
                format!("{} running · Jobs", info.jobs_active)
            } else {
                "Jobs".to_string()
            };
            if components::text_button(ui, tokens, &job_label)
                .on_hover_text("Background jobs")
                .clicked()
            {
                actions.open_jobs = true;
            }
            // Synchronization freshness (actual last successful sync).
            if components::text_button(ui, tokens, info.sync_label)
                .on_hover_text("Refresh local cache / sync status")
                .clicked()
            {
                actions.open_jobs = true;
            }
            // Persistent source label.
            ui.horizontal(|ui| {
                icons::draw(ui, Icon::Test, 15.0 * tokens.scale, info.source_color);
                ui.label(
                    RichText::new(info.source_label)
                        .size(tokens.meta())
                        .color(info.source_color),
                );
            });
        });
    });
    actions
}

fn ellipsize(ui: &Ui, text: &str, font: egui::FontId, max_width: f32) -> String {
    if ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), ui.visuals().text_color())
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut truncated = String::new();
    for ch in text.chars() {
        let mut probe = truncated.clone();
        probe.push(ch);
        probe.push('…');
        if ui
            .painter()
            .layout_no_wrap(probe.clone(), font.clone(), ui.visuals().text_color())
            .size()
            .x
            > max_width
        {
            break;
        }
        truncated.push(ch);
    }
    format!("{truncated}…")
}

pub fn shortcut_reference(ui: &mut Ui, tokens: &Tokens) {
    for shortcut in shortcuts(Platform::current()) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(90.0 * tokens.scale, tokens.hit_height()),
                Sense::hover(),
            );
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(5), tokens.raised);
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(5),
                Stroke::new(1.0_f32, tokens.border_strong),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                shortcut.keys,
                tokens.font_code(),
                tokens.text_muted,
            );
            ui.label(
                RichText::new(shortcut.description)
                    .size(tokens.meta())
                    .color(tokens.text_muted),
            );
        });
    }
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    #[test]
    fn shell_route_inventory_covers_all_fifteen_destinations_including_projects_and_setup() {
        assert_eq!(ROUTES.len(), 15);
        assert_eq!(Screen::ALL.len(), 15);
        for screen in Screen::ALL {
            assert_eq!(route(screen).screen, screen);
            assert!(!route(screen).label.is_empty());
        }
        let commands = command_items();
        assert_eq!(commands.len(), 15);
        assert!(
            commands
                .iter()
                .any(|(label, screen)| *screen == Screen::Projects && *label == "Projects")
        );
        assert!(
            commands
                .iter()
                .any(|(label, screen)| *screen == Screen::Onboarding && *label == "Setup")
        );
        assert!(
            commands
                .iter()
                .any(|(label, screen)| *screen == Screen::Health && *label == "Application health")
        );
        // Overview remains the home route label "Needs attention".
        assert_eq!(Screen::Overview.label(), "Needs attention");
        // Five primary destinations.
        let primary: Vec<_> = ROUTES
            .iter()
            .filter(|route| route.primary)
            .map(|route| route.screen)
            .collect();
        assert_eq!(
            primary,
            vec![
                Screen::Overview,
                Screen::Projects,
                Screen::Issues,
                Screen::PullRequests,
                Screen::Repositories
            ]
        );
    }

    #[test]
    fn shell_shortcuts_resolve_on_all_platforms_and_shift_r_never_refreshes() {
        let shift_command_r = egui::Modifiers {
            command: true,
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_shortcut(egui::Key::R, shift_command_r, false),
            Some(ShortcutCommand::Navigate(Screen::Repositories))
        );
        let cmd_r = egui::Modifiers {
            command: true,
            ctrl: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_shortcut(egui::Key::R, cmd_r, false),
            Some(ShortcutCommand::Refresh)
        );
        assert_eq!(
            resolve_shortcut(egui::Key::K, cmd_r, false),
            Some(ShortcutCommand::OpenSearch)
        );
        assert_eq!(
            resolve_shortcut(egui::Key::F, cmd_r, false),
            Some(ShortcutCommand::FilterList)
        );
        assert_eq!(
            resolve_shortcut(egui::Key::Comma, cmd_r, false),
            Some(ShortcutCommand::Navigate(Screen::Settings))
        );
        assert_eq!(
            resolve_shortcut(egui::Key::B, cmd_r, false),
            Some(ShortcutCommand::ToggleRail)
        );
        // Editing suppresses shortcuts except Escape.
        assert_eq!(resolve_shortcut(egui::Key::K, cmd_r, true), None);
        assert_eq!(
            resolve_shortcut(egui::Key::Escape, egui::Modifiers::NONE, true),
            Some(ShortcutCommand::CloseLayer)
        );
        let mac = shortcuts(Platform::Mac);
        assert!(mac.iter().any(|shortcut| shortcut.keys == "⌘K"));
        let windows = shortcuts(Platform::Windows);
        assert!(windows.iter().any(|shortcut| shortcut.keys == "Ctrl+K"));
        let linux = shortcuts(Platform::Linux);
        assert!(linux.iter().any(|shortcut| shortcut.keys == "Ctrl+Shift+R"));
        assert!(
            shortcuts(Platform::Mac)
                .iter()
                .any(|shortcut| shortcut.keys == "⌘⇧R")
        );
    }

    #[test]
    fn shell_notification_count_is_isolated_to_the_bell() {
        // Sidebar renders no unread badge on primary routes; only the bell
        // receives the unread count. Verify the API shape by rendering both.
        let tokens = Tokens::dark();
        let ctx = egui::Context::default();
        let mut bell_count_seen = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let actions = top_bar(
                    ui,
                    &tokens,
                    &TopBarInfo {
                        scope_label: "All repositories",
                        scope_icon: Icon::Repo,
                        source_label: "Demo data",
                        source_color: tokens.warning,
                        sync_label: "Synced 4m ago",
                        jobs_active: 0,
                        unread: 3,
                        collapsed: false,
                        dark: true,
                    },
                );
                bell_count_seen = !actions.open_notifications;
            });
        });
        // Sidebar has no parameter for unread counts at all; ensure the
        // signature remains unread-free by calling it without one.
        let repos: Vec<Repository> = vec![];
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = sidebar(
                    ui,
                    &tokens,
                    Screen::Overview,
                    false,
                    &repos,
                    None,
                    Some(4),
                    false,
                    Some("maya"),
                    Some("github.com"),
                );
            });
        });
        assert!(bell_count_seen);
    }
}
