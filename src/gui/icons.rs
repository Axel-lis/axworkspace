//! Iconografía vectorial propia dibujada con primitivas de egui (sin dependencias nuevas).
use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Grid,
    Sparkles,
    Plug,
    Cpu,
    Clock,
    Activity,
    Sliders,
    Search,
    Refresh,
    Star,
    Folder,
    Terminal,
    Code,
    External,
    Play,
    Eye,
    Check,
    Close,
    Alert,
    ChevronDown,
    ArrowLeft,
    Copy,
    Trash,
    Plus,
    File,
    Server,
    Shield,
    Globe,
    Branch,
    History,
    List,
}

struct D<'a> {
    painter: &'a Painter,
    rect: Rect,
    color: Color32,
    stroke: Stroke,
}

impl<'a> D<'a> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        egui::pos2(
            self.rect.min.x + self.rect.width() * x,
            self.rect.min.y + self.rect.height() * y,
        )
    }

    fn seg(&self, a: (f32, f32), b: (f32, f32)) {
        self.painter.line_segment([self.p(a.0, a.1), self.p(b.0, b.1)], self.stroke);
    }

    fn poly(&self, points: &[(f32, f32)]) {
        for pair in points.windows(2) {
            self.seg(pair[0], pair[1]);
        }
    }

    fn circle(&self, x: f32, y: f32, xr: f32, yr: f32) {
        let center = self.p(x, y);
        let rx = self.rect.width() * xr;
        let ry = self.rect.height() * yr;
        if (rx - ry).abs() < 0.01 {
            self.painter.circle_stroke(center, rx, self.stroke);
        } else {
            self.painter
                .add(Shape::ellipse_stroke(center, egui::vec2(rx, ry), self.stroke));
        }
    }

    fn dot(&self, x: f32, y: f32, r: f32) {
        self.painter
            .circle_filled(self.p(x, y), self.rect.width() * r, self.color);
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, radius: u8) {
        let rect = Rect::from_min_size(
            self.p(x, y),
            egui::vec2(self.rect.width() * w, self.rect.height() * h),
        );
        self.painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            self.stroke,
            StrokeKind::Inside,
        );
    }

    fn filled_poly(&self, points: &[(f32, f32)], fill: Color32) {
        let pts: Vec<Pos2> = points.iter().map(|p| self.p(p.0, p.1)).collect();
        self.painter
            .add(Shape::convex_polygon(pts, fill, Stroke::NONE));
    }
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_filled(painter, rect, icon, color, false);
}

pub fn paint_filled(painter: &Painter, rect: Rect, icon: Icon, color: Color32, filled: bool) {
    let width = (rect.width() * 0.075).clamp(1.0, 2.0);
    let d = D {
        painter,
        rect,
        color,
        stroke: Stroke::new(width, color),
    };
    match icon {
        Icon::Grid => {
            d.rect(0.14, 0.14, 0.30, 0.30, 3);
            d.rect(0.56, 0.14, 0.30, 0.30, 3);
            d.rect(0.14, 0.56, 0.30, 0.30, 3);
            d.rect(0.56, 0.56, 0.30, 0.30, 3);
        }
        Icon::Sparkles => {
            d.filled_poly(
                &[(0.5, 0.08), (0.60, 0.40), (0.92, 0.5), (0.60, 0.60), (0.5, 0.92), (0.40, 0.60), (0.08, 0.5), (0.40, 0.40)],
                if filled { color } else { Color32::TRANSPARENT },
            );
            d.poly(&[(0.5, 0.08), (0.60, 0.40), (0.92, 0.5), (0.60, 0.60), (0.5, 0.92), (0.40, 0.60), (0.08, 0.5), (0.40, 0.40), (0.5, 0.08)]);
            d.dot(0.82, 0.18, 0.045);
            d.dot(0.18, 0.82, 0.045);
        }
        Icon::Plug => {
            d.seg((0.36, 0.10), (0.36, 0.30));
            d.seg((0.64, 0.10), (0.64, 0.30));
            d.rect(0.26, 0.30, 0.48, 0.30, 4);
            d.poly(&[(0.5, 0.60), (0.5, 0.76), (0.30, 0.76), (0.30, 0.90)]);
        }
        Icon::Cpu => {
            d.rect(0.24, 0.24, 0.52, 0.52, 4);
            d.rect(0.40, 0.40, 0.20, 0.20, 3);
            for x in [0.36, 0.5, 0.64] {
                d.seg((x, 0.10), (x, 0.24));
                d.seg((x, 0.76), (x, 0.90));
            }
            for y in [0.36, 0.5, 0.64] {
                d.seg((0.10, y), (0.24, y));
                d.seg((0.76, y), (0.90, y));
            }
        }
        Icon::Clock | Icon::History => {
            d.circle(0.5, 0.5, 0.36, 0.36);
            d.seg((0.5, 0.5), (0.5, 0.28));
            d.seg((0.5, 0.5), (0.68, 0.58));
            if icon == Icon::History {
                d.poly(&[(0.20, 0.30), (0.13, 0.38), (0.24, 0.42)]);
            }
        }
        Icon::Activity => {
            d.poly(&[(0.08, 0.52), (0.34, 0.52), (0.44, 0.28), (0.58, 0.74), (0.68, 0.52), (0.92, 0.52)]);
        }
        Icon::Sliders => {
            for y in [0.28, 0.5, 0.72] {
                d.seg((0.12, y), (0.88, y));
            }
            d.circle(0.36, 0.28, 0.07, 0.07);
            d.circle(0.64, 0.5, 0.07, 0.07);
            d.circle(0.42, 0.72, 0.07, 0.07);
        }
        Icon::Search => {
            d.circle(0.42, 0.42, 0.24, 0.24);
            d.seg((0.60, 0.60), (0.86, 0.86));
        }
        Icon::Refresh => {
            let pts: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let a = -2.35 + (i as f32) * 0.42;
                    (0.5 + a.cos() * 0.34, 0.5 + a.sin() * 0.34)
                })
                .collect();
            d.poly(&pts);
            d.poly(&[(0.78, 0.18), (0.88, 0.30), (0.72, 0.36)]);
        }
        Icon::Star => {
            let pts = [
                (0.5, 0.08),
                (0.62, 0.36),
                (0.92, 0.38),
                (0.68, 0.56),
                (0.76, 0.86),
                (0.5, 0.68),
                (0.24, 0.86),
                (0.32, 0.56),
                (0.08, 0.38),
                (0.38, 0.36),
                (0.5, 0.08),
            ];
            if filled {
                d.filled_poly(&pts[..pts.len() - 1], color);
            } else {
                d.poly(&pts);
            }
        }
        Icon::Folder => {
            d.poly(&[(0.10, 0.24), (0.42, 0.24), (0.52, 0.36), (0.90, 0.36), (0.90, 0.82), (0.10, 0.82), (0.10, 0.24)]);
        }
        Icon::Terminal => {
            d.rect(0.10, 0.16, 0.80, 0.68, 5);
            d.poly(&[(0.28, 0.36), (0.44, 0.5), (0.28, 0.64)]);
            d.seg((0.54, 0.66), (0.72, 0.66));
        }
        Icon::Code => {
            d.poly(&[(0.34, 0.28), (0.16, 0.5), (0.34, 0.72)]);
            d.poly(&[(0.66, 0.28), (0.84, 0.5), (0.66, 0.72)]);
            d.seg((0.56, 0.24), (0.44, 0.76));
        }
        Icon::External => {
            d.poly(&[(0.36, 0.14), (0.86, 0.14), (0.86, 0.64)]);
            d.seg((0.84, 0.16), (0.46, 0.54));
            d.rect(0.14, 0.28, 0.58, 0.58, 4);
        }
        Icon::Play => {
            d.filled_poly(&[(0.30, 0.18), (0.78, 0.5), (0.30, 0.82)], color);
        }
        Icon::Eye => {
            d.poly(&[(0.08, 0.5), (0.26, 0.28), (0.74, 0.28), (0.92, 0.5), (0.74, 0.72), (0.26, 0.72), (0.08, 0.5)]);
            d.circle(0.5, 0.5, 0.13, 0.13);
        }
        Icon::Check => {
            d.poly(&[(0.16, 0.54), (0.42, 0.78), (0.86, 0.26)]);
        }
        Icon::Close => {
            d.seg((0.24, 0.24), (0.76, 0.76));
            d.seg((0.76, 0.24), (0.24, 0.76));
        }
        Icon::Alert => {
            d.poly(&[(0.5, 0.12), (0.88, 0.80), (0.12, 0.80), (0.5, 0.12)]);
            d.seg((0.5, 0.38), (0.5, 0.60));
            d.dot(0.5, 0.70, 0.035);
        }
        Icon::ChevronDown => {
            d.poly(&[(0.22, 0.34), (0.5, 0.68), (0.78, 0.34)]);
        }
        Icon::ArrowLeft => {
            d.seg((0.84, 0.5), (0.20, 0.5));
            d.poly(&[(0.38, 0.28), (0.18, 0.5), (0.38, 0.72)]);
        }
        Icon::Copy => {
            d.rect(0.32, 0.32, 0.54, 0.54, 4);
            d.poly(&[(0.14, 0.68), (0.14, 0.18), (0.66, 0.18), (0.66, 0.32)]);
        }
        Icon::Trash => {
            d.seg((0.16, 0.24), (0.84, 0.24));
            d.poly(&[(0.28, 0.24), (0.34, 0.84), (0.66, 0.84), (0.72, 0.24)]);
            d.seg((0.42, 0.20), (0.42, 0.12));
            d.seg((0.58, 0.20), (0.58, 0.12));
            d.seg((0.43, 0.38), (0.44, 0.66));
            d.seg((0.57, 0.38), (0.56, 0.66));
        }
        Icon::Plus => {
            d.seg((0.5, 0.16), (0.5, 0.84));
            d.seg((0.16, 0.5), (0.84, 0.5));
        }
        Icon::File => {
            d.poly(&[(0.28, 0.10), (0.62, 0.10), (0.78, 0.26), (0.78, 0.90), (0.28, 0.90), (0.28, 0.10)]);
            d.seg((0.62, 0.10), (0.62, 0.26));
            d.seg((0.62, 0.26), (0.78, 0.26));
            d.seg((0.40, 0.46), (0.66, 0.46));
            d.seg((0.40, 0.62), (0.66, 0.62));
        }
        Icon::Server => {
            d.rect(0.16, 0.18, 0.68, 0.26, 4);
            d.rect(0.16, 0.56, 0.68, 0.26, 4);
            d.dot(0.28, 0.31, 0.035);
            d.dot(0.28, 0.69, 0.035);
        }
        Icon::Shield => {
            d.poly(&[(0.5, 0.10), (0.80, 0.20), (0.80, 0.48), (0.66, 0.72), (0.5, 0.88), (0.34, 0.72), (0.20, 0.48), (0.20, 0.20), (0.5, 0.10)]);
            d.poly(&[(0.36, 0.48), (0.47, 0.60), (0.66, 0.36)]);
        }
        Icon::Globe => {
            d.circle(0.5, 0.5, 0.36, 0.36);
            d.seg((0.14, 0.5), (0.86, 0.5));
            d.circle(0.5, 0.5, 0.16, 0.36);
        }
        Icon::Branch => {
            d.circle(0.30, 0.24, 0.09, 0.09);
            d.circle(0.30, 0.76, 0.09, 0.09);
            d.circle(0.72, 0.34, 0.09, 0.09);
            d.poly(&[(0.30, 0.33), (0.30, 0.67)]);
            d.poly(&[(0.30, 0.45), (0.56, 0.45), (0.68, 0.40)]);
        }
        Icon::List => {
            for y in [0.28, 0.5, 0.72] {
                d.seg((0.36, y), (0.88, y));
                d.dot(0.20, y, 0.04);
            }
        }
    }
}
