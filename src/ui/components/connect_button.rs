use crate::core::types::ConnectionState;
use crate::ui::theme::Theme;
use crate::ui::widgets::lerp_color;
use eframe::egui::{Color32, CursorIcon, Pos2, Response, Sense, Stroke, Ui, Vec2};

pub struct ConnectButton<'a> {
    state: &'a ConnectionState,
    theme: &'a Theme,
    has_error: bool,
}

impl<'a> ConnectButton<'a> {
    pub fn new(state: &'a ConnectionState, theme: &'a Theme, has_error: bool) -> Self {
        Self {
            state,
            theme,
            has_error,
        }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(176.0), Sense::click());
        let busy = matches!(
            self.state,
            ConnectionState::Connecting | ConnectionState::Disconnecting
        );
        let label = match self.state {
            ConnectionState::Connected => "Отключить VPN",
            ConnectionState::Connecting => "Отменить подключение",
            ConnectionState::Disconnecting => "Отключение VPN",
            ConnectionState::Disconnected => "Подключить VPN",
        };
        response.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(
                eframe::egui::WidgetType::Button,
                ui.is_enabled(),
                label,
            )
        });
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let id = ui.make_persistent_id("hero_connect_btn");
        let hover = ui.ctx().animate_bool_with_time(
            id.with("hover"),
            response.hovered() || response.has_focus(),
            0.18,
        );
        let press = ui.ctx().animate_bool_with_time(
            id.with("press"),
            response.is_pointer_button_down_on(),
            0.09,
        );
        let connected = ui.ctx().animate_bool_with_time(
            id.with("connected"),
            *self.state == ConnectionState::Connected,
            0.32,
        );
        let color = lerp_color(self.theme.accent, self.theme.green, connected);
        let radius = 73.0 + hover * 2.0 - press * 3.0;
        let center = rect.center();
        let painter = ui.painter();
        painter.circle_filled(
            center + Vec2::new(0.0, 4.0),
            radius + 3.0,
            Color32::from_black_alpha(35),
        );
        painter.circle_filled(
            center,
            radius + 6.0 + hover * 3.0,
            lerp_color(Color32::TRANSPARENT, self.theme.accent_glow, hover * 0.65),
        );
        painter.circle_filled(
            center,
            radius,
            lerp_color(
                self.theme.surface,
                self.theme.surface_active,
                0.25 + hover * 0.4,
            ),
        );
        painter.circle_stroke(center, radius, Stroke::new(2.0 + hover * 0.5, color));
        painter.circle_stroke(
            center,
            radius - 2.5,
            Stroke::new(1.0_f32, lerp_color(self.theme.surface, color, 0.2)),
        );
        if self.has_error && *self.state == ConnectionState::Disconnected {
            painter.circle_stroke(center, radius + 4.0, Stroke::new(1.0_f32, self.theme.red));
        }
        if busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
            let time = ui.ctx().input(|i| i.time);
            crate::ui::widgets::draw_spinner(painter, center, radius + 4.0, color, time * 0.55);
        }
        draw_power_symbol(
            painter,
            center,
            32.0 - press * 1.5,
            lerp_color(self.theme.text_main, self.theme.green, connected),
        );
        response.on_hover_text(label)
    }
}

fn draw_power_symbol(painter: &eframe::egui::Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(3.0_f32, color);
    let radius = size * 0.72;
    let n_points = 32;

    let pi = std::f32::consts::PI;
    let start_angle = 1.5 * pi + 0.44;
    let end_angle = 1.5 * pi + 2.0 * pi - 0.44;

    let mut prev = Pos2::new(
        center.x + radius * start_angle.cos(),
        center.y + radius * start_angle.sin(),
    );
    for i in 1..=n_points {
        let t = i as f32 / n_points as f32;
        let angle = start_angle + t * (end_angle - start_angle);
        let pt = Pos2::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        );
        painter.line_segment([prev, pt], stroke);
        prev = pt;
    }

    let top = Pos2::new(center.x, center.y - radius - 3.5);
    let bottom = Pos2::new(center.x, center.y + 2.5);
    painter.line_segment([top, bottom], stroke);
}
