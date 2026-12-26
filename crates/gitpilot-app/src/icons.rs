//! Consistent native icon drawing. Icons are 24-unit outline glyphs drawn with
//! vector strokes so they scale with the UI and never depend on Unicode
//! placeholder glyphs. The folded-wing brand mark is also painted natively.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum Icon {
    Inbox,
    Pr,
    Issue,
    Board,
    Repo,
    Search,
    Down,
    Up,
    Next,
    Arrow,
    Back,
    Close,
    Tools,
    Settings,
    Bell,
    Sun,
    Moon,
    Panel,
    Refresh,
    Filter,
    List,
    Fail,
    Ok,
    Stop,
    Wait,
    Person,
    Review,
    Test,
    Plane,
    Cube,
    Web,
    Pulse,
    File,
    Branch,
    Circle,
    Progress,
    Lock,
    Diff,
    Eye,
    Plus,
}

#[allow(dead_code)]
impl Icon {
    pub fn name(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Pr => "pull request",
            Self::Issue => "issue",
            Self::Board => "board",
            Self::Repo => "repository",
            Self::Search => "search",
            Self::Down => "down",
            Self::Up => "up",
            Self::Next => "next",
            Self::Arrow => "arrow",
            Self::Back => "back",
            Self::Close => "close",
            Self::Tools => "more tools",
            Self::Settings => "settings",
            Self::Bell => "notifications",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::Panel => "toggle sidebar",
            Self::Refresh => "refresh",
            Self::Filter => "filter",
            Self::List => "list",
            Self::Fail => "failed",
            Self::Ok => "passed",
            Self::Stop => "blocked",
            Self::Wait => "pending",
            Self::Person => "person",
            Self::Review => "review",
            Self::Test => "demo data",
            Self::Plane => "release",
            Self::Cube => "package",
            Self::Web => "web console",
            Self::Pulse => "telemetry",
            Self::File => "file",
            Self::Branch => "branch",
            Self::Circle => "todo",
            Self::Progress => "in progress",
            Self::Lock => "read only",
            Self::Diff => "diff",
            Self::Eye => "in review",
            Self::Plus => "add",
        }
    }
}

/// Draw an icon into a new square allocation of `size` points.
pub fn draw(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint(ui.painter(), rect, icon, color);
    response
}

/// Paint an icon inside `rect`. Stroke width adapts to icon size.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new((rect.width() / 12.5_f32).max(1.0_f32), color);
    let p: Box<dyn Fn(f32, f32) -> Pos2> = Box::new(move |x: f32, y: f32| {
        pos2(
            rect.min.x + rect.width() * x / 24.0,
            rect.min.y + rect.height() * y / 24.0,
        )
    });
    let line = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let circle = |cx: f32, cy: f32, r: f32| {
        painter.circle_stroke(p(cx, cy), rect.width() * r / 24.0, stroke);
    };
    let rect_stroke = |x1: f32, y1: f32, x2: f32, y2: f32| {
        painter.rect_stroke(
            Rect::from_min_max(p(x1, y1), p(x2, y2)),
            egui::CornerRadius::same(2),
            stroke,
            egui::StrokeKind::Inside,
        );
    };
    match icon {
        Icon::Inbox => {
            line(&[
                (3.0, 14.0),
                (6.0, 5.0),
                (18.0, 5.0),
                (21.0, 14.0),
                (21.0, 19.0),
                (3.0, 19.0),
                (3.0, 14.0),
            ]);
            line(&[
                (3.0, 14.0),
                (8.0, 14.0),
                (9.5, 17.0),
                (14.5, 17.0),
                (16.0, 14.0),
                (21.0, 14.0),
            ]);
        }
        Icon::Pr => {
            line(&[(5.0, 7.0), (5.0, 17.0)]);
            line(&[(16.0, 4.0), (17.0, 4.0), (19.0, 4.0), (19.0, 17.0)]);
            line(&[(15.0, 1.0), (12.0, 4.0), (15.0, 7.0)]);
            line(&[(12.0, 4.0), (16.0, 4.0)]);
            circle(5.0, 2.5, 2.5);
            circle(5.0, 19.0, 2.5);
            circle(19.0, 19.0, 2.5);
        }
        Icon::Issue => {
            circle(12.0, 12.0, 10.0);
            painter.circle_filled(p(12.0, 12.0), rect.width() * 2.0 / 24.0, color);
        }
        Icon::Board => {
            rect_stroke(3.0, 4.0, 21.0, 20.0);
            line(&[(9.0, 4.0), (9.0, 20.0)]);
            line(&[(15.0, 4.0), (15.0, 20.0)]);
        }
        Icon::Repo => {
            line(&[(6.0, 3.0), (19.0, 3.0), (19.0, 21.0), (6.0, 21.0)]);
            line(&[(6.0, 21.0), (3.0, 21.0), (3.0, 6.0), (6.0, 3.0)]);
            line(&[(3.0, 18.0), (6.0, 15.0), (19.0, 15.0)]);
            line(&[
                (8.0, 6.0),
                (8.0, 11.0),
                (10.0, 9.5),
                (12.0, 11.0),
                (12.0, 6.0),
            ]);
        }
        Icon::Search => {
            circle(10.5, 10.5, 7.5);
            line(&[(16.0, 16.0), (21.0, 21.0)]);
        }
        Icon::Down => line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]),
        Icon::Up => line(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)]),
        Icon::Next => line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]),
        Icon::Arrow => {
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(14.0, 6.0), (20.0, 12.0), (14.0, 18.0)]);
        }
        Icon::Back => {
            line(&[(20.0, 12.0), (4.0, 12.0)]);
            line(&[(10.0, 6.0), (4.0, 12.0), (10.0, 18.0)]);
        }
        Icon::Close => line(&[(6.0, 6.0), (18.0, 18.0)]),
        Icon::Tools => {
            rect_stroke(3.0, 3.0, 10.0, 10.0);
            rect_stroke(14.0, 3.0, 21.0, 10.0);
            rect_stroke(3.0, 14.0, 10.0, 21.0);
            line(&[(14.0, 17.5), (21.0, 17.5)]);
            line(&[(17.5, 14.0), (17.5, 21.0)]);
        }
        Icon::Settings => {
            circle(12.0, 12.0, 3.5);
            circle(12.0, 12.0, 8.5);
            line(&[(12.0, 2.0), (12.0, 4.0)]);
            line(&[(12.0, 20.0), (12.0, 22.0)]);
            line(&[(2.0, 12.0), (4.0, 12.0)]);
            line(&[(20.0, 12.0), (22.0, 12.0)]);
        }
        Icon::Bell => {
            line(&[(4.0, 17.0), (20.0, 17.0), (18.0, 13.0), (18.0, 9.0)]);
            line(&[
                (18.0, 9.0),
                (16.0, 5.0),
                (12.0, 3.0),
                (8.0, 5.0),
                (6.0, 9.0),
                (6.0, 13.0),
                (4.0, 17.0),
            ]);
            line(&[(10.0, 20.0), (12.0, 22.0), (14.0, 20.0)]);
            line(&[(12.0, 1.0), (12.0, 3.0)]);
        }
        Icon::Sun => {
            circle(12.0, 12.0, 5.0);
            for (x1, y1, x2, y2) in [
                (12.0, 2.0, 12.0, 4.0),
                (12.0, 20.0, 12.0, 22.0),
                (2.0, 12.0, 4.0, 12.0),
                (20.0, 12.0, 22.0, 12.0),
                (5.0, 5.0, 6.5, 6.5),
                (17.5, 17.5, 19.0, 19.0),
                (5.0, 19.0, 6.5, 17.5),
                (17.5, 6.5, 19.0, 5.0),
            ] {
                line(&[(x1, y1), (x2, y2)]);
            }
        }
        Icon::Moon => {
            line(&[
                (21.0, 13.0),
                (18.0, 15.0),
                (14.0, 15.0),
                (11.0, 12.0),
                (11.0, 8.0),
                (13.0, 4.0),
            ]);
            line(&[
                (13.0, 4.0),
                (8.0, 4.0),
                (4.0, 8.0),
                (4.0, 14.0),
                (8.0, 20.0),
                (14.0, 20.0),
                (18.0, 18.0),
                (21.0, 13.0),
            ]);
        }
        Icon::Panel => {
            rect_stroke(3.0, 4.0, 21.0, 20.0);
            line(&[(9.0, 4.0), (9.0, 20.0)]);
        }
        Icon::Refresh => {
            line(&[
                (20.0, 10.0),
                (18.0, 6.0),
                (14.0, 4.0),
                (9.0, 4.0),
                (5.0, 7.0),
                (4.0, 9.0),
            ]);
            line(&[(4.0, 4.0), (4.0, 9.0), (9.0, 9.0)]);
            line(&[
                (4.0, 14.0),
                (6.0, 18.0),
                (10.0, 20.0),
                (15.0, 20.0),
                (19.0, 17.0),
                (20.0, 15.0),
            ]);
            line(&[(20.0, 20.0), (20.0, 15.0), (15.0, 15.0)]);
        }
        Icon::Filter => {
            line(&[(3.0, 6.0), (21.0, 6.0)]);
            line(&[(6.0, 12.0), (18.0, 12.0)]);
            line(&[(9.0, 18.0), (15.0, 18.0)]);
        }
        Icon::List => {
            for y in [6.0, 12.0, 18.0] {
                painter.circle_filled(p(4.5, y), rect.width() / 28.0, color);
                line(&[(9.0, y), (20.0, y)]);
            }
        }
        Icon::Fail => {
            circle(12.0, 12.0, 10.0);
            line(&[(8.5, 8.5), (15.5, 15.5)]);
            line(&[(15.5, 8.5), (8.5, 15.5)]);
        }
        Icon::Ok => {
            circle(12.0, 12.0, 10.0);
            line(&[(7.5, 12.0), (10.5, 15.0), (16.5, 9.0)]);
        }
        Icon::Stop => {
            circle(12.0, 12.0, 10.0);
            line(&[(7.0, 12.0), (17.0, 12.0)]);
        }
        Icon::Wait => {
            circle(12.0, 12.0, 10.0);
            line(&[(12.0, 6.0), (12.0, 12.0), (16.0, 14.0)]);
        }
        Icon::Person => {
            circle(9.0, 7.0, 4.0);
            line(&[
                (2.0, 21.0),
                (2.0, 19.0),
                (4.0, 16.0),
                (7.0, 14.0),
                (11.0, 14.0),
                (14.0, 16.0),
                (16.0, 19.0),
                (16.0, 21.0),
            ]);
            line(&[(16.0, 10.0), (22.0, 10.0)]);
            line(&[(19.0, 7.0), (19.0, 13.0)]);
        }
        Icon::Review => {
            rect_stroke(3.0, 5.0, 21.0, 17.0);
            line(&[(9.0, 17.0), (4.0, 21.0), (4.0, 17.0)]);
            line(&[(8.0, 11.0), (11.0, 14.0), (16.0, 9.0)]);
        }
        Icon::Test => {
            line(&[(9.0, 3.0), (15.0, 3.0)]);
            line(&[
                (10.0, 3.0),
                (10.0, 10.0),
                (4.0, 19.0),
                (5.0, 21.0),
                (19.0, 21.0),
                (20.0, 19.0),
                (14.0, 10.0),
                (14.0, 3.0),
            ]);
            line(&[(8.0, 15.0), (16.0, 15.0)]);
        }
        Icon::Plane => {
            line(&[
                (3.0, 11.0),
                (21.0, 3.0),
                (14.0, 21.0),
                (11.0, 13.0),
                (3.0, 11.0),
            ]);
            line(&[(11.0, 13.0), (21.0, 3.0)]);
        }
        Icon::Cube => {
            line(&[
                (12.0, 2.0),
                (3.0, 7.0),
                (3.0, 17.0),
                (12.0, 22.0),
                (21.0, 17.0),
                (21.0, 7.0),
                (12.0, 2.0),
            ]);
            line(&[(3.0, 7.0), (12.0, 12.0), (21.0, 7.0)]);
            line(&[(12.0, 12.0), (12.0, 22.0)]);
        }
        Icon::Web => {
            rect_stroke(3.0, 4.0, 21.0, 20.0);
            line(&[(3.0, 9.0), (21.0, 9.0)]);
            line(&[(6.0, 6.5), (7.0, 6.5)]);
        }
        Icon::Pulse => line(&[
            (2.0, 12.0),
            (7.0, 12.0),
            (10.0, 4.0),
            (14.0, 20.0),
            (17.0, 12.0),
            (22.0, 12.0),
        ]),
        Icon::File => {
            line(&[
                (5.0, 3.0),
                (14.0, 3.0),
                (19.0, 8.0),
                (19.0, 21.0),
                (5.0, 21.0),
                (5.0, 3.0),
            ]);
            line(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)]);
            line(&[(9.0, 13.0), (15.0, 13.0)]);
            line(&[(9.0, 17.0), (14.0, 17.0)]);
        }
        Icon::Branch => {
            line(&[(6.0, 3.0), (6.0, 17.0)]);
            line(&[
                (18.0, 3.0),
                (18.0, 10.0),
                (16.0, 14.0),
                (13.0, 16.0),
                (6.0, 17.0),
            ]);
            circle(6.0, 19.0, 2.5);
            circle(18.0, 3.0, 2.5);
        }
        Icon::Circle => circle(12.0, 12.0, 9.0),
        Icon::Progress => {
            circle(12.0, 12.0, 9.0);
            painter.rect_filled(
                Rect::from_min_max(p(12.0, 3.0), p(21.0, 21.0)),
                egui::CornerRadius::same(2),
                color,
            );
        }
        Icon::Lock => {
            rect_stroke(5.0, 10.0, 19.0, 21.0);
            line(&[
                (8.0, 10.0),
                (8.0, 7.0),
                (10.0, 4.0),
                (12.0, 3.0),
                (14.0, 4.0),
                (16.0, 7.0),
                (16.0, 10.0),
            ]);
        }
        Icon::Diff => {
            rect_stroke(4.0, 4.0, 20.0, 20.0);
            line(&[(8.0, 8.0), (13.0, 8.0)]);
            line(&[(10.5, 5.5), (10.5, 10.5)]);
            line(&[(11.0, 16.0), (16.0, 16.0)]);
        }
        Icon::Eye => {
            line(&[
                (2.0, 12.0),
                (6.0, 7.0),
                (12.0, 5.0),
                (18.0, 7.0),
                (22.0, 12.0),
                (18.0, 17.0),
                (12.0, 19.0),
                (6.0, 17.0),
                (2.0, 12.0),
            ]);
            circle(12.0, 12.0, 3.0);
        }
        Icon::Plus => {
            line(&[(12.0, 4.0), (12.0, 20.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
        }
    }
    if icon == Icon::Close {
        line(&[(6.0, 18.0), (18.0, 6.0)]);
    }
}

/// Draw the folded-wing brand mark. Uses only opaque colors.
pub fn brand_mark(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_brand_mark(ui.painter(), rect);
    response
}

pub fn paint_brand_mark(painter: &Painter, rect: Rect) {
    let accent = Color32::from_rgb(255, 152, 95);
    let shadow = Color32::from_rgb(217, 106, 52);
    let p = |x: f32, y: f32| {
        pos2(
            rect.min.x + rect.width() * x / 32.0,
            rect.min.y + rect.height() * y / 32.0,
        )
    };
    painter.add(Shape::convex_polygon(
        vec![p(1.0, 13.0), p(31.0, 1.0), p(11.0, 18.0), p(1.0, 15.0)],
        accent,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![p(14.0, 20.0), p(31.0, 1.0), p(23.0, 30.0), p(21.0, 30.0)],
        accent,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![p(11.0, 21.0), p(15.0, 25.0), p(9.0, 29.0)],
        shadow,
        Stroke::NONE,
    ));
}
