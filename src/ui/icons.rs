use egui::{pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

/// Crisp monochrome vector icons drawn with `egui::Painter`.
/// Zero emoji tofu across Windows, macOS, and Linux at any DPI scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Dashboard,
    Terminal,
    Users,
    Plug,
    Globe,
    Sliders,
    Sun,
    Moon,
    Folder,
    Play,
    Stop,
    Restart,
    Skull,
    Eye,
    EyeOff,
    Search,
    Copy,
    Download,
    Upload,
    Warning,
    Check,
    X,
    Refresh,
    Pin,
    Trash,
    ExternalLink,
    Language,
    Save,
    Archive,
    Undo,
}

pub fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = (rect.width().min(rect.height()) * 0.44).max(4.0);
    let sw = (s * 0.24).clamp(1.25, 2.0);
    let stroke = Stroke::new(sw, color);

    match icon {
        Icon::Dashboard => {
            let g = s * 0.18;
            let q = s * 0.78;
            let r1 = Rect::from_min_max(pos2(c.x - s, c.y - s), pos2(c.x - g, c.y - g));
            let r2 = Rect::from_min_max(pos2(c.x + g, c.y - s), pos2(c.x + s, c.y - q * 0.1));
            let r3 = Rect::from_min_max(pos2(c.x - s, c.y + g), pos2(c.x - g, c.y + s));
            let r4 = Rect::from_min_max(pos2(c.x + g, c.y + g * 1.4), pos2(c.x + s, c.y + s));
            for r in [r1, r2, r3, r4] {
                painter.rect_stroke(r, CornerRadius::same(1), stroke, StrokeKind::Inside);
            }
        }
        Icon::Terminal => {
            let box_r = Rect::from_center_size(c, vec2(s * 2.0, s * 1.65));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.55, c.y - s * 0.28),
                    pos2(c.x - s * 0.15, c.y + s * 0.05),
                    pos2(c.x - s * 0.55, c.y + s * 0.36),
                ],
                stroke,
            ));
            painter.line_segment(
                [
                    pos2(c.x + s * 0.05, c.y + s * 0.36),
                    pos2(c.x + s * 0.55, c.y + s * 0.36),
                ],
                stroke,
            );
        }
        Icon::Users => {
            painter.circle_stroke(pos2(c.x - s * 0.25, c.y - s * 0.36), s * 0.36, stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.9, c.y + s * 0.72),
                    pos2(c.x - s * 0.75, c.y + s * 0.25),
                    pos2(c.x - s * 0.25, c.y + s * 0.14),
                    pos2(c.x + s * 0.25, c.y + s * 0.25),
                    pos2(c.x + s * 0.4, c.y + s * 0.72),
                ],
                stroke,
            ));
            painter.circle_stroke(pos2(c.x + s * 0.48, c.y - s * 0.26), s * 0.24, stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x + s * 0.55, c.y + s * 0.16),
                    pos2(c.x + s * 0.85, c.y + s * 0.30),
                    pos2(c.x + s * 0.95, c.y + s * 0.70),
                ],
                stroke,
            ));
        }
        Icon::Plug => {
            painter.line_segment(
                [pos2(c.x - s * 0.32, c.y - s * 0.9), pos2(c.x - s * 0.32, c.y - s * 0.25)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.32, c.y - s * 0.9), pos2(c.x + s * 0.32, c.y - s * 0.25)],
                stroke,
            );
            let body = Rect::from_min_max(pos2(c.x - s * 0.62, c.y - s * 0.25), pos2(c.x + s * 0.62, c.y + s * 0.38));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [pos2(c.x, c.y + s * 0.38), pos2(c.x, c.y + s * 0.92)],
                stroke,
            );
        }
        Icon::Globe => {
            let r = s * 0.92;
            painter.circle_stroke(c, r, stroke);
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
            let ell_l = [
                pos2(c.x, c.y - r),
                pos2(c.x - r * 0.45, c.y - r * 0.5),
                pos2(c.x - r * 0.45, c.y + r * 0.5),
                pos2(c.x, c.y + r),
            ];
            let ell_r = [
                pos2(c.x, c.y - r),
                pos2(c.x + r * 0.45, c.y - r * 0.5),
                pos2(c.x + r * 0.45, c.y + r * 0.5),
                pos2(c.x, c.y + r),
            ];
            painter.add(Shape::line(ell_l.to_vec(), stroke));
            painter.add(Shape::line(ell_r.to_vec(), stroke));
        }
        Icon::Sliders => {
            for (i, knob_x) in [(-0.35_f32), 0.35, -0.1].iter().enumerate() {
                let y = c.y + (i as f32 - 1.0) * s * 0.62;
                painter.line_segment([pos2(c.x - s * 0.9, y), pos2(c.x + s * 0.9, y)], stroke);
                painter.circle_filled(pos2(c.x + knob_x * s, y), s * 0.24, color);
            }
        }
        Icon::Sun => {
            painter.circle_stroke(c, s * 0.44, stroke);
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = ang.sin_cos();
                painter.line_segment(
                    [
                        pos2(c.x + cs * s * 0.66, c.y + sn * s * 0.66),
                        pos2(c.x + cs * s * 0.96, c.y + sn * s * 0.96),
                    ],
                    stroke,
                );
            }
        }
        Icon::Moon => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = -0.65 + (i as f32 / 16.0) * 4.2;
                    pos2(c.x + a.cos() * s * 0.8, c.y + a.sin() * s * 0.8)
                })
                .collect();
            let inner: Vec<Pos2> = (0..=12)
                .rev()
                .map(|i| {
                    let a = -0.5 + (i as f32 / 12.0) * 3.7;
                    pos2(
                        c.x + s * 0.28 + a.cos() * s * 0.6,
                        c.y - s * 0.14 + a.sin() * s * 0.6,
                    )
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            painter.add(Shape::line(inner, stroke));
        }
        Icon::Folder => {
            let pts = vec![
                pos2(c.x - s * 0.95, c.y - s * 0.68),
                pos2(c.x - s * 0.28, c.y - s * 0.68),
                pos2(c.x - s * 0.08, c.y - s * 0.36),
                pos2(c.x + s * 0.95, c.y - s * 0.36),
                pos2(c.x + s * 0.95, c.y + s * 0.72),
                pos2(c.x - s * 0.95, c.y + s * 0.72),
                pos2(c.x - s * 0.95, c.y - s * 0.68),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Play => {
            let tri = vec![
                pos2(c.x - s * 0.55, c.y - s * 0.78),
                pos2(c.x + s * 0.78, c.y),
                pos2(c.x - s * 0.55, c.y + s * 0.78),
            ];
            painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        Icon::Stop => {
            let sq = Rect::from_center_size(c, vec2(s * 1.25, s * 1.25));
            painter.rect_filled(sq, CornerRadius::same(2), color);
        }
        Icon::Restart | Icon::Refresh => {
            draw_arc(painter, c, s * 0.76, -2.5, 1.9, stroke);
            let tip = pos2(c.x + (1.9_f32).cos() * s * 0.76, c.y + (1.9_f32).sin() * s * 0.76);
            painter.add(Shape::line(
                vec![
                    pos2(tip.x + s * 0.12, tip.y - s * 0.35),
                    tip,
                    pos2(tip.x + s * 0.42, tip.y + s * 0.05),
                ],
                stroke,
            ));
        }
        Icon::Skull => {
            painter.circle_stroke(pos2(c.x, c.y - s * 0.12), s * 0.68, stroke);
            painter.circle_filled(pos2(c.x - s * 0.25, c.y - s * 0.18), s * 0.16, color);
            painter.circle_filled(pos2(c.x + s * 0.25, c.y - s * 0.18), s * 0.16, color);
            painter.line_segment(
                [pos2(c.x - s * 0.3, c.y + s * 0.78), pos2(c.x + s * 0.3, c.y + s * 0.78)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x, c.y + s * 0.56), pos2(c.x, c.y + s * 0.82)],
                stroke,
            );
        }
        Icon::Eye => {
            let top = vec![
                pos2(c.x - s * 0.95, c.y),
                pos2(c.x - s * 0.4, c.y - s * 0.55),
                pos2(c.x + s * 0.4, c.y - s * 0.55),
                pos2(c.x + s * 0.95, c.y),
            ];
            let bot = vec![
                pos2(c.x - s * 0.95, c.y),
                pos2(c.x - s * 0.4, c.y + s * 0.55),
                pos2(c.x + s * 0.4, c.y + s * 0.55),
                pos2(c.x + s * 0.95, c.y),
            ];
            painter.add(Shape::line(top, stroke));
            painter.add(Shape::line(bot, stroke));
            painter.circle_filled(c, s * 0.26, color);
        }
        Icon::EyeOff => {
            draw_icon(painter, rect, Icon::Eye, color);
            painter.line_segment(
                [pos2(c.x - s * 0.82, c.y + s * 0.72), pos2(c.x + s * 0.82, c.y - s * 0.72)],
                Stroke::new(sw * 1.15, color),
            );
        }
        Icon::Search => {
            painter.circle_stroke(pos2(c.x - s * 0.16, c.y - s * 0.16), s * 0.58, stroke);
            painter.line_segment(
                [pos2(c.x + s * 0.26, c.y + s * 0.26), pos2(c.x + s * 0.88, c.y + s * 0.88)],
                stroke,
            );
        }
        Icon::Copy => {
            let back = Rect::from_min_max(pos2(c.x - s * 0.78, c.y - s * 0.82), pos2(c.x + s * 0.22, c.y + s * 0.28));
            let front = Rect::from_min_max(pos2(c.x - s * 0.25, c.y - s * 0.25), pos2(c.x + s * 0.78, c.y + s * 0.85));
            painter.rect_stroke(back, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.rect_stroke(front, CornerRadius::same(1), stroke, StrokeKind::Inside);
        }
        Icon::Download => {
            painter.line_segment([pos2(c.x, c.y - s * 0.82), pos2(c.x, c.y + s * 0.35)], stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.48, c.y - s * 0.08),
                    pos2(c.x, c.y + s * 0.42),
                    pos2(c.x + s * 0.48, c.y - s * 0.08),
                ],
                stroke,
            ));
            painter.line_segment(
                [pos2(c.x - s * 0.82, c.y + s * 0.78), pos2(c.x + s * 0.82, c.y + s * 0.78)],
                stroke,
            );
        }
        Icon::Upload => {
            painter.line_segment([pos2(c.x, c.y + s * 0.4), pos2(c.x, c.y - s * 0.72)], stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.48, c.y - s * 0.26),
                    pos2(c.x, c.y - s * 0.76),
                    pos2(c.x + s * 0.48, c.y - s * 0.26),
                ],
                stroke,
            ));
            painter.line_segment(
                [pos2(c.x - s * 0.82, c.y + s * 0.78), pos2(c.x + s * 0.82, c.y + s * 0.78)],
                stroke,
            );
        }
        Icon::Warning => {
            let tri = vec![
                pos2(c.x, c.y - s * 0.86),
                pos2(c.x + s * 0.92, c.y + s * 0.78),
                pos2(c.x - s * 0.92, c.y + s * 0.78),
                pos2(c.x, c.y - s * 0.86),
            ];
            painter.add(Shape::line(tri, stroke));
            painter.line_segment([pos2(c.x, c.y - s * 0.24), pos2(c.x, c.y + s * 0.26)], stroke);
            painter.circle_filled(pos2(c.x, c.y + s * 0.52), sw * 0.7, color);
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.76, c.y + s * 0.04),
                    pos2(c.x - s * 0.2, c.y + s * 0.62),
                    pos2(c.x + s * 0.82, c.y - s * 0.56),
                ],
                stroke,
            ));
        }
        Icon::X => {
            painter.line_segment(
                [pos2(c.x - s * 0.66, c.y - s * 0.66), pos2(c.x + s * 0.66, c.y + s * 0.66)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.66, c.y - s * 0.66), pos2(c.x - s * 0.66, c.y + s * 0.66)],
                stroke,
            );
        }
        Icon::Pin => {
            painter.line_segment([pos2(c.x, c.y + s * 0.15), pos2(c.x, c.y + s * 0.92)], stroke);
            painter.line_segment(
                [pos2(c.x - s * 0.65, c.y + s * 0.15), pos2(c.x + s * 0.65, c.y + s * 0.15)],
                stroke,
            );
            let head = Rect::from_min_max(pos2(c.x - s * 0.4, c.y - s * 0.82), pos2(c.x + s * 0.4, c.y + s * 0.15));
            painter.rect_stroke(head, CornerRadius::same(1), stroke, StrokeKind::Inside);
        }
        Icon::Trash => {
            painter.line_segment(
                [pos2(c.x - s * 0.82, c.y - s * 0.48), pos2(c.x + s * 0.82, c.y - s * 0.48)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.3, c.y - s * 0.78), pos2(c.x + s * 0.3, c.y - s * 0.78)],
                stroke,
            );
            let body = Rect::from_min_max(pos2(c.x - s * 0.58, c.y - s * 0.48), pos2(c.x + s * 0.58, c.y + s * 0.82));
            painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment([pos2(c.x - s * 0.18, c.y - s * 0.14), pos2(c.x - s * 0.18, c.y + s * 0.5)], stroke);
            painter.line_segment([pos2(c.x + s * 0.18, c.y - s * 0.14), pos2(c.x + s * 0.18, c.y + s * 0.5)], stroke);
        }
        Icon::ExternalLink => {
            let box_r = Rect::from_min_max(pos2(c.x - s * 0.82, c.y - s * 0.38), pos2(c.x + s * 0.35, c.y + s * 0.82));
            painter.rect_stroke(box_r, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment([pos2(c.x - s * 0.15, c.y + s * 0.15), pos2(c.x + s * 0.82, c.y - s * 0.82)], stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x + s * 0.25, c.y - s * 0.82),
                    pos2(c.x + s * 0.82, c.y - s * 0.82),
                    pos2(c.x + s * 0.82, c.y - s * 0.25),
                ],
                stroke,
            ));
        }
        Icon::Language => {
            painter.circle_stroke(c, s * 0.86, stroke);
            painter.line_segment([pos2(c.x - s * 0.84, c.y), pos2(c.x + s * 0.84, c.y)], stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x, c.y - s * 0.86),
                    pos2(c.x - s * 0.36, c.y),
                    pos2(c.x, c.y + s * 0.86),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    pos2(c.x, c.y - s * 0.86),
                    pos2(c.x + s * 0.36, c.y),
                    pos2(c.x, c.y + s * 0.86),
                ],
                stroke,
            ));
        }
        Icon::Save => {
            let box_r = Rect::from_center_size(c, vec2(s * 1.72, s * 1.72));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            let slot = Rect::from_min_max(pos2(c.x - s * 0.45, c.y - s * 0.82), pos2(c.x + s * 0.45, c.y - s * 0.2));
            painter.rect_stroke(slot, CornerRadius::same(1), stroke, StrokeKind::Inside);
            let label = Rect::from_min_max(pos2(c.x - s * 0.48, c.y + s * 0.22), pos2(c.x + s * 0.48, c.y + s * 0.82));
            painter.rect_stroke(label, CornerRadius::same(1), stroke, StrokeKind::Inside);
        }
        Icon::Archive => {
            let lid = Rect::from_min_max(pos2(c.x - s * 0.9, c.y - s * 0.78), pos2(c.x + s * 0.9, c.y - s * 0.32));
            let body = Rect::from_min_max(pos2(c.x - s * 0.76, c.y - s * 0.32), pos2(c.x + s * 0.76, c.y + s * 0.82));
            painter.rect_stroke(lid, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment([pos2(c.x - s * 0.26, c.y + s * 0.14), pos2(c.x + s * 0.26, c.y + s * 0.14)], stroke);
        }
        Icon::Undo => {
            draw_arc(painter, pos2(c.x, c.y + s * 0.12), s * 0.72, -std::f32::consts::PI, 0.35, stroke);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - s * 0.88, c.y - s * 0.42),
                    pos2(c.x - s * 0.72, c.y + s * 0.14),
                    pos2(c.x - s * 0.16, c.y - s * 0.04),
                ],
                stroke,
            ));
        }
    }
}

fn draw_arc(painter: &Painter, center: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    let steps = 16usize;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            pos2(center.x + a.cos() * radius, center.y + a.sin() * radius)
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}
