use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Ui, Vec2,
};

use super::theme::{Palette, RADIUS_PANEL};

/// Unified Metric Card + Custom Vector Area Sparkline drawn cleanly with `egui::Painter`.
/// Zero `egui_plot` origin crosshairs, zero clipped axis ticks, crisp interactive hover readout.
#[allow(clippy::too_many_arguments)]
pub fn metric_sparkline_card(
    ui: &mut Ui,
    p: Palette,
    title: &str,
    headline: &str,
    subtitle: &str,
    values: &[f64],
    fixed_max: Option<f64>,
    unit_suffix: &str,
    accent: Color32,
    show_chart: bool,
) {
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Header row: dot + title on left, subtitle on right
            ui.horizontal(|ui| {
                let (dot_r, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                ui.painter().circle_filled(dot_r.center(), 3.0, accent);
                ui.label(
                    RichText::new(title)
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(subtitle).size(11.0).color(p.text_muted));
                });
            });

            ui.add_space(2.0);
            ui.label(
                RichText::new(headline)
                    .size(20.0)
                    .strong()
                    .color(p.text_primary),
            );

            if show_chart {
                ui.add_space(6.0);
                draw_sparkline(ui, p, values, fixed_max, unit_suffix, accent, 54.0);
            }
        });
}

fn draw_sparkline(
    ui: &mut Ui,
    p: Palette,
    values: &[f64],
    fixed_max: Option<f64>,
    unit_suffix: &str,
    accent: Color32,
    height: f32,
) {
    let width = ui.available_width().max(80.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);

    // Subtle chart backdrop
    let bg = if p.dark {
        Color32::from_rgb(20, 20, 24)
    } else {
        Color32::from_rgb(248, 250, 252)
    };
    painter.rect_filled(rect, CornerRadius::same(4), bg);

    let pad_l = 4.0_f32;
    let pad_r = 4.0_f32;
    let pad_t = 6.0_f32;
    let pad_b = 4.0_f32;
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );

    // Compute clean ceiling
    let data_max = values.iter().copied().fold(0.0_f64, f64::max);
    let y_max = match fixed_max {
        Some(m) => m.max(1.0),
        None => nice_ceiling(data_max),
    };

    // Subtle horizontal hairline guides (top & middle)
    let guide_col = if p.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 14)
    };
    let mid_y = inner.center().y;
    painter.line_segment(
        [Pos2::new(inner.left(), inner.top()), Pos2::new(inner.right(), inner.top())],
        Stroke::new(1.0_f32, guide_col),
    );
    if !values.is_empty() {
        painter.line_segment(
            [Pos2::new(inner.left(), mid_y), Pos2::new(inner.right(), mid_y)],
            Stroke::new(1.0_f32, guide_col),
        );
    }

    // Subtle top-right scale indicator (never clips!)
    let scale_txt = format!("{y_max:.0}{unit_suffix}");
    painter.text(
        Pos2::new(inner.right() - 2.0, inner.top() + 1.0),
        Align2::RIGHT_TOP,
        scale_txt,
        FontId::monospace(9.5),
        p.text_muted,
    );

    if values.is_empty() {
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            "Waiting for data...",
            FontId::proportional(10.5),
            p.text_muted,
        );
        return;
    }

    let n = values.len();
    let step_x = if n <= 1 {
        0.0
    } else {
        inner.width() / (n - 1) as f32
    };

    let mut pts: Vec<Pos2> = Vec::with_capacity(n);
    for (i, &val) in values.iter().enumerate() {
        let frac = (val / y_max).clamp(0.0, 1.0) as f32;
        let x = if n == 1 {
            inner.right()
        } else {
            inner.left() + step_x * i as f32
        };
        let y = inner.bottom() - frac * inner.height();
        pts.push(Pos2::new(x, y));
    }

    // Translucent area fill underneath the curve (drawn as vertical quad strips so concave shapes fill accurately)
    let fill_col = Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if p.dark { 34 } else { 42 },
    );
    for pair in pts.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let quad = vec![
            a,
            b,
            Pos2::new(b.x, inner.bottom()),
            Pos2::new(a.x, inner.bottom()),
        ];
        painter.add(Shape::convex_polygon(quad, fill_col, Stroke::NONE));
    }

    // Crisp anti-aliased polyline stroke
    if pts.len() >= 2 {
        painter.add(Shape::line(pts.clone(), Stroke::new(1.8_f32, accent)));
    }

    // Live indicator dot on newest point
    if let Some(&last) = pts.last() {
        painter.circle_filled(last, 2.8, accent);
    }

    // Interactive hover vertical cursor + exact value badge
    if let Some(hover_pos) = response.hover_pos() {
        if inner.contains(hover_pos) && !pts.is_empty() {
            let idx = if n <= 1 {
                0
            } else {
                (((hover_pos.x - inner.left()) / step_x).round() as isize)
                    .clamp(0, (n - 1) as isize) as usize
            };
            let pt = pts[idx];
            let val = values[idx];
            painter.line_segment(
                [Pos2::new(pt.x, inner.top()), Pos2::new(pt.x, inner.bottom())],
                Stroke::new(1.0_f32, p.border_strong),
            );
            painter.circle_filled(pt, 3.5, accent);
            let txt = format!("{val:.1}{unit_suffix}");
            painter.text(
                Pos2::new(inner.left() + 2.0, inner.top() + 1.0),
                Align2::LEFT_TOP,
                txt,
                FontId::monospace(10.0),
                p.text_primary,
            );
        }
    }

    // Hairline border around chart canvas
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
}

fn nice_ceiling(max_val: f64) -> f64 {
    if max_val <= 10.0 {
        return 10.0;
    }
    let mag = 10_f64.powf(max_val.log10().floor());
    let norm = max_val / mag;
    let nice = if norm <= 1.2 {
        1.2
    } else if norm <= 1.5 {
        1.5
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 2.5 {
        2.5
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * mag
}
