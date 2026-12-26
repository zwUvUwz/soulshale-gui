use std::sync::Arc;

use egui::epaint::Shadow;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Style, TextStyle, Ui, Vec2, Visuals,
};

use super::icons::{draw_icon, Icon};

// Modern Desktop Utility Geometry Tokens (Modrinth / Linear / VS Code aesthetic)
pub const RADIUS_CONTROL: u8 = 5;
pub const RADIUS_PANEL: u8 = 8;
pub const BTN_H: f32 = 28.0;
pub const BTN_LG_H: f32 = 34.0;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub canvas: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_elevated: Color32,
    pub console_bg: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_bg: Color32,
    pub ok: Color32,
    pub ok_bg: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub err: Color32,
    pub err_bg: Color32,
    pub violet: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// Refined neutral charcoal dark theme (Modrinth / Linear / VS Code Dark).
    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: Color32::from_rgb(16, 17, 20),
            sidebar: Color32::from_rgb(22, 23, 27),
            surface: Color32::from_rgb(26, 28, 33),
            surface_elevated: Color32::from_rgb(33, 35, 42),
            console_bg: Color32::from_rgb(12, 13, 16),
            control: Color32::from_rgb(36, 39, 46),
            control_hover: Color32::from_rgb(47, 51, 60),
            control_active: Color32::from_rgb(30, 58, 95),
            border: Color32::from_rgb(46, 49, 58),
            border_strong: Color32::from_rgb(70, 75, 88),
            text_primary: Color32::from_rgb(240, 242, 246),
            text_secondary: Color32::from_rgb(170, 176, 189),
            text_muted: Color32::from_rgb(118, 124, 138),
            accent: Color32::from_rgb(59, 130, 246),
            accent_bg: Color32::from_rgb(24, 42, 72),
            ok: Color32::from_rgb(34, 197, 94),
            ok_bg: Color32::from_rgb(18, 42, 28),
            warn: Color32::from_rgb(245, 180, 35),
            warn_bg: Color32::from_rgb(48, 38, 16),
            err: Color32::from_rgb(239, 68, 68),
            err_bg: Color32::from_rgb(52, 22, 24),
            violet: Color32::from_rgb(168, 85, 247),
        }
    }

    /// Crisp desktop utility light theme (Linear / GitHub Light).
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: Color32::from_rgb(243, 245, 248),
            sidebar: Color32::from_rgb(255, 255, 255),
            surface: Color32::from_rgb(255, 255, 255),
            surface_elevated: Color32::from_rgb(249, 250, 252),
            console_bg: Color32::from_rgb(248, 250, 252),
            control: Color32::from_rgb(241, 243, 246),
            control_hover: Color32::from_rgb(228, 231, 236),
            control_active: Color32::from_rgb(219, 234, 254),
            border: Color32::from_rgb(212, 217, 224),
            border_strong: Color32::from_rgb(156, 163, 175),
            text_primary: Color32::from_rgb(17, 24, 39),
            text_secondary: Color32::from_rgb(71, 80, 94),
            text_muted: Color32::from_rgb(107, 114, 128),
            accent: Color32::from_rgb(37, 99, 235),
            accent_bg: Color32::from_rgb(219, 234, 254),
            ok: Color32::from_rgb(22, 163, 74),
            ok_bg: Color32::from_rgb(220, 252, 231),
            warn: Color32::from_rgb(180, 116, 0),
            warn_bg: Color32::from_rgb(254, 243, 199),
            err: Color32::from_rgb(220, 38, 38),
            err_bg: Color32::from_rgb(254, 226, 226),
            violet: Color32::from_rgb(124, 58, 237),
        }
    }
}

pub fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let ui_candidates: &[&str] = &[
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_ui".to_owned());
            break;
        }
    }

    let mono_candidates: &[&str] = &[
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "sys_mono".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "sys_mono".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_palette(ctx: &egui::Context, p: Palette) {
    let mut style = Style::default();
    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.dark_mode = p.dark;
    visuals.panel_fill = p.canvas;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.console_bg;
    visuals.faint_bg_color = if p.dark {
        Color32::from_rgb(22, 24, 29)
    } else {
        Color32::from_rgb(248, 250, 252)
    };
    visuals.code_bg_color = p.control;

    visuals.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 110 } else { 36 }),
    };

    visuals.selection.bg_fill = p.accent_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let r = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = r;

    visuals.widgets.inactive.bg_fill = p.control;
    visuals.widgets.inactive.weak_bg_fill = p.control;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = r;

    visuals.widgets.hovered.bg_fill = p.control_hover;
    visuals.widgets.hovered.weak_bg_fill = p.control_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = r;

    visuals.widgets.active.bg_fill = p.control_active;
    visuals.widgets.active.weak_bg_fill = p.control_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = r;

    visuals.widgets.open.bg_fill = p.control_hover;
    visuals.widgets.open.weak_bg_fill = p.control_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.open.corner_radius = r;

    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 4.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.interact_size = Vec2::new(36.0, BTN_H);

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(18.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.2, FontFamily::Monospace),
    );

    ctx.set_style(style);
}

pub fn panel_frame(p: Palette) -> Frame {
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::same(14))
}

pub fn card_header(ui: &mut Ui, p: Palette, icon: Icon, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        draw_icon(ui.painter(), r, icon, p.text_secondary);
        ui.label(
            RichText::new(title)
                .size(11.0)
                .strong()
                .color(p.text_secondary),
        );
    });
}

pub fn pill_badge(ui: &mut Ui, bg: Color32, fg: Color32, border_col: Color32, text: &str) {
    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border_col))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

pub fn empty_state(ui: &mut Ui, p: Palette, icon: Icon, message: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        draw_icon(ui.painter(), r, icon, p.text_muted);
        ui.add_space(6.0);
        ui.label(RichText::new(message).size(12.5).color(p.text_muted));
        ui.add_space(18.0);
    });
}

/// Uniform height KPI card with optional icon and crisp hierarchy.
pub fn kpi_card(
    ui: &mut Ui,
    p: Palette,
    icon: Icon,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
) {
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(64.0);
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                draw_icon(ui.painter(), ir, icon, accent);
                ui.label(
                    RichText::new(title)
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(value)
                    .size(19.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(RichText::new(subtitle).size(11.0).color(p.text_muted));
        });
}

/// Uniform segmented / filter chip.
pub fn seg_button(ui: &mut Ui, p: Palette, selected: bool, label: &str, width: f32) -> bool {
    let (bg, fg, border) = if selected {
        (p.accent_bg, p.accent, Stroke::new(1.0_f32, p.accent))
    } else {
        (p.control, p.text_secondary, Stroke::new(1.0_f32, p.border))
    };
    let btn = egui::Button::new(RichText::new(label).size(12.0).strong().color(fg))
        .fill(bg)
        .stroke(border)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(Vec2::new(width, BTN_H));
    ui.add(btn).clicked()
}

/// Uniform secondary toolbar button.
pub fn tool_button(ui: &mut Ui, p: Palette, enabled: bool, label: &str, width: f32) -> bool {
    let fg = if enabled { p.text_primary } else { p.text_muted };
    let bg = if enabled { p.control } else { p.surface };
    let btn = egui::Button::new(RichText::new(label).size(12.0).color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(Vec2::new(width, BTN_H));
    ui.add_enabled(enabled, btn).clicked()
}

/// Secondary button with a crisp centered vector icon + label.
pub fn tool_icon_button(
    ui: &mut Ui,
    p: Palette,
    enabled: bool,
    icon: Icon,
    label: &str,
    width: f32,
) -> bool {
    draw_icon_text_button(
        ui,
        enabled,
        icon,
        label,
        if enabled { p.control } else { p.surface },
        p.control_hover,
        if enabled { p.text_primary } else { p.text_muted },
        Stroke::new(1.0_f32, p.border),
        width,
        BTN_H,
        false,
    )
}

/// Solid accent/semantic button (fixed crisp width & height, never stretched unintentionally).
pub fn solid_button(
    ui: &mut Ui,
    enabled: bool,
    label: &str,
    bg: Color32,
    fg: Color32,
    width: f32,
    height: f32,
) -> bool {
    let actual_bg = if enabled {
        bg
    } else {
        Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 65)
    };
    let actual_fg = if enabled {
        fg
    } else {
        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 140)
    };
    let btn = egui::Button::new(RichText::new(label).size(12.2).strong().color(actual_fg))
        .fill(actual_bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(Vec2::new(width, height));
    ui.add_enabled(enabled, btn).clicked()
}

/// Solid accent/semantic button with crisp vector icon + label.
#[allow(clippy::too_many_arguments)]
pub fn solid_icon_button(
    ui: &mut Ui,
    enabled: bool,
    icon: Icon,
    label: &str,
    bg: Color32,
    fg: Color32,
    width: f32,
    height: f32,
) -> bool {
    let actual_bg = if enabled {
        bg
    } else {
        Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 65)
    };
    let actual_fg = if enabled {
        fg
    } else {
        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 140)
    };
    let hover_bg = Color32::from_rgba_unmultiplied(
        actual_bg.r().saturating_add(16),
        actual_bg.g().saturating_add(16),
        actual_bg.b().saturating_add(16),
        actual_bg.a(),
    );
    draw_icon_text_button(
        ui,
        enabled,
        icon,
        label,
        actual_bg,
        hover_bg,
        actual_fg,
        Stroke::NONE,
        width,
        height,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_text_button(
    ui: &mut Ui,
    enabled: bool,
    icon: Icon,
    label: &str,
    bg: Color32,
    hover_bg: Color32,
    fg: Color32,
    stroke: Stroke,
    width: f32,
    height: f32,
    bold: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let font = if bold {
        FontId::new(12.2, FontFamily::Proportional)
    } else {
        FontId::new(12.0, FontFamily::Proportional)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, fg);
    let icon_sz = 13.0_f32;
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let content_w = icon_sz + gap + galley.size().x;
    let desired_w = width.max(content_w + 18.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(desired_w, height), sense);

    let fill = if enabled && resp.hovered() {
        hover_bg
    } else {
        bg
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        fill,
        stroke,
        StrokeKind::Inside,
    );

    let start_x = rect.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        pos2(start_x + icon_sz * 0.5, rect.center().y),
        vec2(icon_sz, icon_sz),
    );
    draw_icon(painter, icon_rect, icon, fg);
    if !label.is_empty() {
        painter.galley(
            pos2(start_x + icon_sz + gap, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    enabled && resp.clicked()
}

/// Square icon-only button with hover tooltip.
pub fn icon_only_button(
    ui: &mut Ui,
    p: Palette,
    enabled: bool,
    icon: Icon,
    tooltip: &str,
    size: f32,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    let fill = if enabled && resp.hovered() {
        p.control_hover
    } else if enabled {
        p.control
    } else {
        p.surface
    };
    let fg = if enabled { p.text_primary } else { p.text_muted };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        fill,
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(6.0);
    draw_icon(painter, inner, icon, fg);
    if !tooltip.is_empty() {
        resp.clone().on_hover_text(tooltip);
    }
    enabled && resp.clicked()
}

/// Compact inline toast banner.
pub fn toast_banner(ui: &mut Ui, icon: Icon, bg: Color32, fg: Color32, text: &str) {
    Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                draw_icon(ui.painter(), r, icon, fg);
                ui.label(RichText::new(text).size(12.0).color(fg));
            });
        });
}

/// Crisp 64x64 geometric window icon.
pub fn build_app_icon() -> egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let fx = (x as f32 - 31.5) / 31.5;
            let fy = (y as f32 - 31.5) / 31.5;
            let rx = (fx.abs() - 0.78).max(0.0);
            let ry = (fy.abs() - 0.78).max(0.0);
            if (rx * rx + ry * ry).sqrt() <= 0.20 {
                let diamond = fx.abs() * 1.15 + fy.abs() * 0.95;
                if diamond <= 0.56 {
                    rgba[idx] = 59;
                    rgba[idx + 1] = 130;
                    rgba[idx + 2] = 246;
                    rgba[idx + 3] = 255;
                } else {
                    rgba[idx] = 22;
                    rgba[idx + 1] = 23;
                    rgba[idx + 2] = 27;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

#[allow(dead_code)]
fn _keep_align2() {
    let _ = Align2::CENTER_CENTER;
}
