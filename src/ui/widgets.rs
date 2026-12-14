use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Margin, Painter, Pos2,
    Rect, Response, Sense, Stroke, Ui, Vec2,
};

#[derive(Clone, Copy)]
pub enum BtnStyle {
    Primary,
    Success,
    Danger,
    Secondary,
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

/// Draws single-line text clipped with "…" if it exceeds `max_width`.
pub fn draw_clipped_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    max_width: f32,
    text: &str,
    font_id: FontId,
    color: Color32,
) {
    if max_width <= 8.0 {
        return;
    }
    let full = painter.layout_no_wrap(text.to_string(), font_id.clone(), color);
    if full.size().x <= max_width {
        painter.galley(aligned_pos(pos, align, full.size()), full, color);
        return;
    }

    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = String::from("…");
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        let g = painter.layout_no_wrap(cand.clone(), font_id.clone(), color);
        if g.size().x <= max_width {
            best = cand;
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let galley = painter.layout_no_wrap(best, font_id, color);
    painter.galley(aligned_pos(pos, align, galley.size()), galley, color);
}

fn aligned_pos(pos: Pos2, align: Align2, size: Vec2) -> Pos2 {
    let x = match align.x() {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - size.x * 0.5,
        egui::Align::Max => pos.x - size.x,
    };
    let y = match align.y() {
        egui::Align::Min => pos.y,
        egui::Align::Center => pos.y - size.y * 0.5,
        egui::Align::Max => pos.y - size.y,
    };
    Pos2::new(x, y)
}

pub fn animated_button(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    text: &str,
    style: BtnStyle,
    loading: bool,
    min_width: f32,
) -> Response {
    let font_id = FontId::new(12.5, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id.clone(), Color32::WHITE);
    let text_w = galley.size().x;
    let spinner_space = if loading { 20.0 } else { 0.0 };
    let width = (text_w + spinner_space + 26.0).max(min_width);
    let height = 34.0;

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let is_hovered = response.hovered() || response.has_focus();
    let is_pressed = response.is_pointer_button_down_on();

    let id = ui.make_persistent_id(id_salt);
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("hov"), is_hovered, 0.12);
    let press_t = ui
        .ctx()
        .animate_bool_with_time(id.with("prs"), is_pressed, 0.06);

    let (base_bg, hover_bg, press_bg, base_border, text_color) = match style {
        BtnStyle::Primary => (
            theme.accent,
            Color32::from_rgb(176, 161, 255),
            Color32::from_rgb(129, 109, 228),
            theme.accent,
            theme.bg,
        ),
        BtnStyle::Success => (
            theme.green,
            Color32::from_rgb(24, 205, 145),
            Color32::from_rgb(5, 150, 105),
            Color32::from_rgb(52, 211, 153),
            theme.bg,
        ),
        BtnStyle::Danger => (
            theme.red,
            Color32::from_rgb(248, 88, 88),
            Color32::from_rgb(185, 28, 28),
            Color32::from_rgb(252, 129, 129),
            theme.bg,
        ),
        BtnStyle::Secondary => (
            theme.surface,
            theme.surface_hover,
            theme.surface_active,
            theme.border,
            theme.text_main,
        ),
    };

    let mut fill = lerp_color(base_bg, hover_bg, hover_t);
    fill = lerp_color(fill, press_bg, press_t);

    if loading {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
        let time = ui.ctx().input(|i| i.time);
        let pulse = ((time * 4.0).sin() as f32 + 1.0) * 0.5;
        fill = lerp_color(fill, hover_bg, pulse * 0.35);
    }

    let draw_rect = rect.translate(Vec2::new(0.0, press_t * 1.2));
    let border_col = lerp_color(
        base_border,
        Color32::from_rgba_unmultiplied(255, 255, 255, 95),
        hover_t * 0.45,
    );

    let painter = ui.painter();
    painter.rect(
        draw_rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0_f32, border_col),
        eframe::egui::StrokeKind::Middle,
    );

    if loading {
        let time = ui.ctx().input(|i| i.time);
        let total_w = 14.0 + 6.0 + text_w;
        let start_x = draw_rect.center().x - total_w * 0.5;
        let spinner_center = Pos2::new(start_x + 6.0, draw_rect.center().y);
        draw_spinner(painter, spinner_center, 5.5, text_color, time);
        painter.text(
            Pos2::new(start_x + 18.0, draw_rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font_id,
            text_color,
        );
    } else {
        painter.text(
            draw_rect.center(),
            Align2::CENTER_CENTER,
            text,
            font_id,
            text_color,
        );
    }

    response
}

pub fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    draw_fn: fn(&Painter, Pos2, f32, Color32),
    icon_size: f32,
    normal_col: Color32,
    hover_col: Color32,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(id_salt);
    let hov_t = ui.ctx().animate_bool_with_time(
        id.with("h"),
        response.hovered() || response.has_focus(),
        0.16,
    );
    let prs_t =
        ui.ctx()
            .animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.06);

    let draw_rect = rect.translate(Vec2::new(0.0, prs_t * 0.8));
    let painter = ui.painter();
    if hov_t > 0.02 {
        let bg = Color32::from_rgba_unmultiplied(
            theme.surface_active.r(),
            theme.surface_active.g(),
            theme.surface_active.b(),
            (hov_t * 210.0) as u8,
        );
        painter.rect_filled(draw_rect, CornerRadius::same(7), bg);
    }
    let col = lerp_color(normal_col, hover_col, hov_t);
    draw_fn(painter, draw_rect.center(), icon_size, col);

    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// 34x34 header action button with icon and optional primary accent fill or pulse.
pub fn header_icon_button(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    draw_fn: fn(&Painter, Pos2, f32, Color32),
    primary: bool,
    active_pulse: bool,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(34.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(id_salt);
    let hov_t = ui.ctx().animate_bool_with_time(
        id.with("h"),
        response.hovered() || response.has_focus(),
        0.16,
    );
    let prs_t =
        ui.ctx()
            .animate_bool_with_time(id.with("p"), response.is_pointer_button_down_on(), 0.06);

    let (base_bg, hov_bg, prs_bg, base_border, icon_col) = if primary {
        (
            theme.accent,
            Color32::from_rgb(115, 118, 250),
            Color32::from_rgb(79, 70, 229),
            Color32::from_rgb(129, 132, 252),
            Color32::WHITE,
        )
    } else {
        (
            theme.surface,
            theme.surface_hover,
            theme.surface_active,
            theme.border,
            theme.text_main,
        )
    };

    let mut fill = lerp_color(base_bg, hov_bg, hov_t);
    fill = lerp_color(fill, prs_bg, prs_t);
    if active_pulse {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
        let time = ui.ctx().input(|i| i.time);
        let pulse = ((time * 5.0).sin() as f32 + 1.0) * 0.5;
        fill = lerp_color(fill, theme.accent, pulse * 0.35);
    }

    let draw_rect = rect.translate(Vec2::new(0.0, prs_t * 1.1));
    let border = if active_pulse {
        theme.accent
    } else {
        lerp_color(
            base_border,
            Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            hov_t * 0.45,
        )
    };

    let painter = ui.painter();
    painter.rect(
        draw_rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0_f32, border),
        eframe::egui::StrokeKind::Middle,
    );
    let ic = if active_pulse && !primary {
        theme.accent
    } else {
        icon_col
    };
    draw_fn(painter, draw_rect.center(), 16.5, ic);

    response.on_hover_text(tooltip)
}

/// Three bouncing dots in a smooth wave pattern while pinging a server row.
pub fn draw_ping_wave(
    painter: &Painter,
    right_pos: Pos2,
    time: f64,
    row_seed: usize,
    theme: &Theme,
) {
    let spacing = 7.0;
    let base_x = right_pos.x - 16.0;
    let cy = right_pos.y;
    for idx in 0..3 {
        let phase = (time * 6.5) as f32 - (idx as f32) * 0.78 - (row_seed as f32) * 0.4;
        let wave = phase.sin();
        let offset_y = -wave * 2.8;
        let alpha_mix = (wave + 1.0) * 0.5;
        let col = lerp_color(theme.text_dim, theme.accent, alpha_mix);
        let x = base_x + (idx as f32 - 1.0) * spacing;
        painter.circle_filled(Pos2::new(x, cy + offset_y), 2.2, col);
    }
}

/// Unified 34px-tall dark input box with optional embedded search icon and clear button.
pub fn styled_text_input(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    text: &mut String,
    hint: &str,
    width: f32,
    with_search_icon: bool,
) -> egui::Response {
    let height = 34.0;
    let total_width = width.max(60.0);
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(total_width, height), Sense::hover());

    let id = ui.make_persistent_id(id_salt);
    let edit_id = id.with("te");
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));
    let focus_t = ui
        .ctx()
        .animate_bool_with_time(id.with("f"), has_focus, 0.12);

    let border_col = lerp_color(theme.border, theme.accent, focus_t);
    let bg_col = lerp_color(theme.input_bg, Color32::from_rgb(13, 18, 28), focus_t * 0.5);

    ui.painter().rect(
        outer_rect,
        CornerRadius::same(8),
        bg_col,
        Stroke::new(1.0_f32 + focus_t * 0.3, border_col),
        eframe::egui::StrokeKind::Middle,
    );

    let left_pad = if with_search_icon { 30.0 } else { 10.0 };
    let show_clear = !text.is_empty();
    let right_pad = if show_clear { 28.0 } else { 10.0 };

    if with_search_icon {
        let icon_pos = Pos2::new(outer_rect.left() + 16.0, outer_rect.center().y);
        DrawIcons::search(
            ui.painter(),
            icon_pos,
            13.5,
            lerp_color(theme.text_dim, theme.accent, focus_t),
        );
    }

    let edit_rect = Rect::from_min_max(
        Pos2::new(outer_rect.left() + left_pad, outer_rect.top() + 5.0),
        Pos2::new(
            (outer_rect.right() - right_pad).max(outer_rect.left() + left_pad + 20.0),
            outer_rect.bottom() - 5.0,
        ),
    );

    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
    let te_resp = child_ui.add_sized(
        edit_rect.size(),
        egui::TextEdit::singleline(text)
            .id(edit_id)
            .frame(false)
            .margin(Margin::symmetric(0, 2))
            .hint_text(egui::RichText::new(hint).color(theme.text_dim)),
    );

    if show_clear {
        let clr_rect = Rect::from_center_size(
            Pos2::new(outer_rect.right() - 14.0, outer_rect.center().y),
            Vec2::splat(20.0),
        );
        let clr_resp = ui.interact(clr_rect, id.with("clr"), Sense::click());
        if clr_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        DrawIcons::close(
            ui.painter(),
            clr_rect.center(),
            10.5,
            if clr_resp.hovered() {
                theme.text_main
            } else {
                theme.text_dim
            },
        );
        if clr_resp.clicked() {
            text.clear();
        }
    }

    te_resp
}

pub fn toggle_switch(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    on: &mut bool,
    active_col: Color32,
) -> Response {
    let desired_size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let id = ui.make_persistent_id(id_salt);
    let anim_t = ui.ctx().animate_bool_with_time(id, *on, 0.14);
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("h"), response.hovered(), 0.10);

    let track_off = theme.surface_active;
    let track_col = lerp_color(track_off, active_col, anim_t);
    let border_col = lerp_color(
        theme.border,
        active_col,
        (anim_t * 0.8 + hover_t * 0.4).min(1.0),
    );

    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(11),
        track_col,
        Stroke::new(1.0_f32, border_col),
        eframe::egui::StrokeKind::Middle,
    );

    let radius = 7.5;
    let min_x = rect.left() + 11.0;
    let max_x = rect.right() - 11.0;
    let thumb_x = min_x + (max_x - min_x) * anim_t;
    let thumb_center = Pos2::new(thumb_x, rect.center().y);

    let thumb_col = lerp_color(Color32::from_rgb(170, 180, 200), Color32::WHITE, anim_t);
    painter.circle_filled(thumb_center, radius, thumb_col);

    response
}

pub fn draw_spinner(painter: &Painter, center: Pos2, radius: f32, color: Color32, time: f64) {
    let start_angle = (time * 6.0) as f32;
    let sweep = std::f32::consts::PI * 1.35;
    let segments = 16;
    let stroke = Stroke::new(2.0_f32, color);

    let mut prev = Pos2::new(
        center.x + radius * start_angle.cos(),
        center.y + radius * start_angle.sin(),
    );
    for i in 1..=segments {
        let a = start_angle + (i as f32 / segments as f32) * sweep;
        let pt = Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
        painter.line_segment([prev, pt], stroke);
        prev = pt;
    }
}

pub fn draw_progress_wave(ui: &mut Ui, theme: &Theme, label: &str) {
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(30));
    let time = ui.ctx().input(|i| i.time);
    let desired_width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(desired_width, 30.0), Sense::hover());

    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(8),
        theme.surface,
        Stroke::new(1.0_f32, theme.accent),
        eframe::egui::StrokeKind::Middle,
    );

    let bar_w = rect.width() * 0.35;
    let t = ((time * 0.9) % 1.4) as f32;
    let x_start = (rect.left() - bar_w) + t * (rect.width() + bar_w);
    let x1 = x_start.max(rect.left() + 2.0);
    let x2 = (x_start + bar_w).min(rect.right() - 2.0);

    if x2 > x1 {
        let wave_rect = Rect::from_min_max(
            Pos2::new(x1, rect.top() + 2.0),
            Pos2::new(x2, rect.bottom() - 2.0),
        );
        painter.rect_filled(
            wave_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(155, 138, 251, 45),
        );
    }

    draw_spinner(
        painter,
        Pos2::new(rect.left() + 16.0, rect.center().y),
        5.5,
        theme.accent,
        time,
    );
    draw_clipped_text(
        painter,
        Pos2::new(rect.left() + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        (rect.width() - 40.0).max(20.0),
        label,
        FontId::new(11.5, FontFamily::Proportional),
        theme.text_main,
    );
}

/// Dismissible notification toast banner with optional action button (e.g. "Журнал").
pub fn draw_toast_banner(
    ui: &mut Ui,
    theme: &Theme,
    message: &str,
    is_error: bool,
    action_label: Option<&str>,
) -> (bool, bool) {
    let mut dismissed = false;
    let mut action_clicked = false;

    let accent = if is_error { theme.red } else { theme.green };
    let bg = if is_error {
        Color32::from_rgb(38, 18, 24)
    } else {
        Color32::from_rgb(16, 36, 30)
    };

    let avail = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(avail, 34.0), Sense::hover());
    response.on_hover_text(message);
    let painter = ui.painter();

    painter.rect(
        rect,
        CornerRadius::same(9),
        bg,
        Stroke::new(1.0_f32, accent),
        eframe::egui::StrokeKind::Middle,
    );
    painter.circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 3.5, accent);

    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Vec2::splat(20.0),
    );
    let close_resp = ui.interact(close_rect, ui.id().with("toast_close"), Sense::click());
    if close_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    DrawIcons::close(
        painter,
        close_rect.center(),
        10.5,
        if close_resp.hovered() {
            Color32::WHITE
        } else {
            theme.text_muted
        },
    );
    if close_resp.clicked() {
        dismissed = true;
    }

    let mut right_edge = close_rect.left() - 6.0;
    if let Some(act) = action_label {
        let font = FontId::new(11.0, FontFamily::Proportional);
        let g = painter.layout_no_wrap(act.to_string(), font.clone(), Color32::WHITE);
        let btn_w = g.size().x + 14.0;
        let btn_rect = Rect::from_center_size(
            Pos2::new(right_edge - btn_w * 0.5, rect.center().y),
            Vec2::new(btn_w, 22.0),
        );
        let act_resp = ui.interact(btn_rect, ui.id().with("toast_act"), Sense::click());
        if act_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let btn_bg = if act_resp.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 36)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        };
        painter.rect_filled(btn_rect, CornerRadius::same(5), btn_bg);
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            act,
            font,
            Color32::WHITE,
        );
        if act_resp.clicked() {
            action_clicked = true;
        }
        right_edge = btn_rect.left() - 8.0;
    }

    let max_text_w = (right_edge - (rect.left() + 26.0)).max(30.0);
    draw_clipped_text(
        painter,
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        max_text_w,
        message,
        FontId::new(11.5, FontFamily::Proportional),
        theme.text_main,
    );

    (dismissed, action_clicked)
}
