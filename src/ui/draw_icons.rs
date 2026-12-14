use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

pub struct DrawIcons;

impl DrawIcons {
    pub fn home(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.45;
        let points = [
            (-1.0, -0.15),
            (0.0, -1.0),
            (1.0, -0.15),
            (1.0, 1.0),
            (0.3, 1.0),
            (0.3, 0.3),
            (-0.3, 0.3),
            (-0.3, 1.0),
            (-1.0, 1.0),
            (-1.0, -0.15),
        ];
        for pair in points.windows(2) {
            painter.line_segment(
                [
                    center + Vec2::new(pair[0].0 * s, pair[0].1 * s),
                    center + Vec2::new(pair[1].0 * s, pair[1].1 * s),
                ],
                Stroke::new(1.6_f32, color),
            );
        }
    }

    /// Lightning bolt (Dashboard)
    pub fn bolt(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.5;
        let stroke = Stroke::new(1.8_f32, color);
        let pts = [
            Pos2::new(center.x + s * 0.15, center.y - s),
            Pos2::new(center.x - s * 0.5, center.y + s * 0.05),
            Pos2::new(center.x, center.y + s * 0.05),
            Pos2::new(center.x - s * 0.15, center.y + s),
            Pos2::new(center.x + s * 0.5, center.y - s * 0.05),
            Pos2::new(center.x, center.y - s * 0.05),
        ];
        painter.line_segment([pts[0], pts[1]], stroke);
        painter.line_segment([pts[1], pts[2]], stroke);
        painter.line_segment([pts[2], pts[3]], stroke);
        painter.line_segment([pts[3], pts[4]], stroke);
        painter.line_segment([pts[4], pts[5]], stroke);
        painter.line_segment([pts[5], pts[0]], stroke);
    }

    /// Full symmetrical Globe with both left and right hemispheres (Servers)
    pub fn globe(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.45;
        let stroke = Stroke::new(1.55_f32, color);

        // Outer circle
        painter.circle_stroke(center, r, stroke);
        // Equator
        painter.line_segment(
            [
                Pos2::new(center.x - r, center.y),
                Pos2::new(center.x + r, center.y),
            ],
            stroke,
        );
        // Prime meridian
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - r),
                Pos2::new(center.x, center.y + r),
            ],
            stroke,
        );

        // Right AND Left meridian arcs
        let n = 16;
        for sign in [-1.0_f32, 1.0_f32] {
            let mut prev = Pos2::new(center.x, center.y - r);
            for i in 1..=n {
                let angle = (i as f32 / n as f32) * std::f32::consts::PI;
                let pt = Pos2::new(
                    center.x + sign * r * 0.52 * angle.sin(),
                    center.y - r * angle.cos(),
                );
                painter.line_segment([prev, pt], stroke);
                prev = pt;
            }
        }
    }

    /// Security shield (Zapret)
    pub fn shield(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.45;
        let stroke = Stroke::new(1.8_f32, color);
        let top_left = Pos2::new(center.x - s, center.y - s * 0.8);
        let top_right = Pos2::new(center.x + s, center.y - s * 0.8);
        let mid_left = Pos2::new(center.x - s, center.y + s * 0.1);
        let mid_right = Pos2::new(center.x + s, center.y + s * 0.1);
        let bottom = Pos2::new(center.x, center.y + s);

        painter.line_segment([top_left, top_right], stroke);
        painter.line_segment([top_left, mid_left], stroke);
        painter.line_segment([top_right, mid_right], stroke);
        painter.line_segment([mid_left, bottom], stroke);
        painter.line_segment([mid_right, bottom], stroke);

        let c1 = Pos2::new(center.x - s * 0.4, center.y);
        let c2 = Pos2::new(center.x - s * 0.05, center.y + s * 0.35);
        let c3 = Pos2::new(center.x + s * 0.45, center.y - s * 0.25);
        painter.line_segment([c1, c2], stroke);
        painter.line_segment([c2, c3], stroke);
    }

    /// Routing fork / split arrows (Routing)
    pub fn routing(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.45;
        let stroke = Stroke::new(1.8_f32, color);
        let start = Pos2::new(center.x - s * 0.7, center.y);
        let mid = Pos2::new(center.x, center.y);
        let top_end = Pos2::new(center.x + s * 0.7, center.y - s * 0.6);
        let bot_end = Pos2::new(center.x + s * 0.7, center.y + s * 0.6);

        painter.line_segment([start, mid], stroke);
        painter.line_segment([mid, top_end], stroke);
        painter.line_segment([mid, bot_end], stroke);

        painter.line_segment(
            [top_end, Pos2::new(top_end.x - s * 0.35, top_end.y)],
            stroke,
        );
        painter.line_segment(
            [top_end, Pos2::new(top_end.x, top_end.y + s * 0.35)],
            stroke,
        );

        painter.line_segment(
            [bot_end, Pos2::new(bot_end.x - s * 0.35, bot_end.y)],
            stroke,
        );
        painter.line_segment(
            [bot_end, Pos2::new(bot_end.x, bot_end.y - s * 0.35)],
            stroke,
        );
    }

    /// Document / log console (Logs)
    pub fn logs(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.42;
        let stroke = Stroke::new(1.6_f32, color);
        let rect = Rect::from_center_size(center, Vec2::new(s * 1.5, s * 1.9));
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            stroke,
            eframe::egui::StrokeKind::Middle,
        );

        let y1 = center.y - s * 0.4;
        let y2 = center.y;
        let y3 = center.y + s * 0.4;
        let left = center.x - s * 0.45;
        let right_full = center.x + s * 0.45;
        let right_half = center.x + s * 0.15;

        painter.line_segment([Pos2::new(left, y1), Pos2::new(right_full, y1)], stroke);
        painter.line_segment([Pos2::new(left, y2), Pos2::new(right_full, y2)], stroke);
        painter.line_segment([Pos2::new(left, y3), Pos2::new(right_half, y3)], stroke);
    }

    /// Settings gear / cog (Settings)
    pub fn gear(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.4;
        let stroke = Stroke::new(1.8_f32, color);
        painter.circle_stroke(center, r * 0.45, stroke);

        let n = 6;
        for i in 0..n {
            let angle = (i as f32 / n as f32) * std::f32::consts::PI * 2.0;
            let inner = Pos2::new(
                center.x + r * 0.6 * angle.cos(),
                center.y + r * 0.6 * angle.sin(),
            );
            let outer = Pos2::new(center.x + r * angle.cos(), center.y + r * angle.sin());
            painter.line_segment([inner, outer], stroke);
        }
    }

    /// Plus icon (+)
    pub fn plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.36;
        let stroke = Stroke::new(2.0_f32, color);
        painter.line_segment(
            [
                Pos2::new(center.x - s, center.y),
                Pos2::new(center.x + s, center.y),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - s),
                Pos2::new(center.x, center.y + s),
            ],
            stroke,
        );
    }

    /// Speedometer / Ping gauge icon (zero-allocation)
    pub fn speedometer(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.44;
        let stroke = Stroke::new(1.7_f32, color);
        let pi = std::f32::consts::PI;
        let start = pi * 0.78;
        let end = pi * 2.22;
        let n = 18;
        let mut prev = Pos2::new(
            center.x + r * start.cos(),
            center.y + r * 0.12 + r * start.sin(),
        );
        for i in 1..=n {
            let a = start + (i as f32 / n as f32) * (end - start);
            let pt = Pos2::new(center.x + r * a.cos(), center.y + r * 0.12 + r * a.sin());
            painter.line_segment([prev, pt], stroke);
            prev = pt;
        }

        let pivot = Pos2::new(center.x, center.y + r * 0.25);
        painter.circle_filled(pivot, 2.0, color);
        let tip = Pos2::new(center.x + r * 0.52, center.y - r * 0.42);
        painter.line_segment([pivot, tip], stroke);
    }

    /// Trash can (Delete)
    pub fn trash(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.38;
        let stroke = Stroke::new(1.6_f32, color);
        let top_left = Pos2::new(center.x - s * 0.7, center.y - s * 0.4);
        let top_right = Pos2::new(center.x + s * 0.7, center.y - s * 0.4);
        let bot_left = Pos2::new(center.x - s * 0.55, center.y + s * 0.9);
        let bot_right = Pos2::new(center.x + s * 0.55, center.y + s * 0.9);

        painter.line_segment([top_left, bot_left], stroke);
        painter.line_segment([bot_left, bot_right], stroke);
        painter.line_segment([bot_right, top_right], stroke);

        let lid_l = Pos2::new(center.x - s * 0.9, center.y - s * 0.4);
        let lid_r = Pos2::new(center.x + s * 0.9, center.y - s * 0.4);
        painter.line_segment([lid_l, lid_r], stroke);

        let h_l = Pos2::new(center.x - s * 0.3, center.y - s * 0.7);
        let h_r = Pos2::new(center.x + s * 0.3, center.y - s * 0.7);
        painter.line_segment([h_l, h_r], stroke);
        painter.line_segment([h_l, Pos2::new(h_l.x, center.y - s * 0.4)], stroke);
        painter.line_segment([h_r, Pos2::new(h_r.x, center.y - s * 0.4)], stroke);
    }

    /// Pencil (Rename / Edit)
    pub fn pencil(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.38;
        let stroke = Stroke::new(1.6_f32, color);
        // Diagonal pen body from bottom-left to top-right
        let tip = Pos2::new(center.x - s * 0.85, center.y + s * 0.85);
        let body_bl = Pos2::new(center.x - s * 0.55, center.y + s * 0.2);
        let body_br = Pos2::new(center.x - s * 0.2, center.y + s * 0.55);
        let top_l = Pos2::new(center.x + s * 0.45, center.y - s * 0.8);
        let top_r = Pos2::new(center.x + s * 0.8, center.y - s * 0.45);

        painter.line_segment([tip, body_bl], stroke);
        painter.line_segment([tip, body_br], stroke);
        painter.line_segment([body_bl, top_l], stroke);
        painter.line_segment([body_br, top_r], stroke);
        painter.line_segment([top_l, top_r], stroke);
    }

    /// Search magnifying glass
    pub fn search(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.32;
        let stroke = Stroke::new(1.8_f32, color);
        let lens_center = Pos2::new(center.x - r * 0.3, center.y - r * 0.3);
        painter.circle_stroke(lens_center, r, stroke);

        let handle_start = Pos2::new(lens_center.x + r * 0.7, lens_center.y + r * 0.7);
        let handle_end = Pos2::new(center.x + size * 0.45, center.y + size * 0.45);
        painter.line_segment([handle_start, handle_end], stroke);
    }

    /// Close (X)
    pub fn close(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.35;
        let stroke = Stroke::new(1.8_f32, color);
        painter.line_segment(
            [
                Pos2::new(center.x - s, center.y - s),
                Pos2::new(center.x + s, center.y + s),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(center.x + s, center.y - s),
                Pos2::new(center.x - s, center.y + s),
            ],
            stroke,
        );
    }

    /// Chevron Right (>)
    pub fn chevron_right(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.35;
        let stroke = Stroke::new(1.8_f32, color);
        let top = Pos2::new(center.x - s * 0.4, center.y - s);
        let mid = Pos2::new(center.x + s * 0.5, center.y);
        let bot = Pos2::new(center.x - s * 0.4, center.y + s);
        painter.line_segment([top, mid], stroke);
        painter.line_segment([mid, bot], stroke);
    }

    /// Info icon (i inside circle)
    pub fn info(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.42;
        let stroke = Stroke::new(1.6_f32, color);
        painter.circle_stroke(center, r, stroke);
        painter.circle_filled(Pos2::new(center.x, center.y - r * 0.45), 1.5, color);
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - r * 0.1),
                Pos2::new(center.x, center.y + r * 0.5),
            ],
            Stroke::new(1.8_f32, color),
        );
    }

    /// Clean symmetrical dual-arc refresh icon with tangent arrowheads
    pub fn refresh(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r = size * 0.38;
        let stroke = Stroke::new(1.65_f32, color);
        let pi = std::f32::consts::PI;

        // Top arc: from -150 deg to -25 deg
        draw_arc_with_arrow(
            painter,
            center,
            r,
            -pi * 0.85,
            -pi * 0.12,
            stroke,
            size * 0.18,
        );
        // Bottom arc: from +30 deg to +155 deg
        draw_arc_with_arrow(
            painter,
            center,
            r,
            pi * 0.15,
            pi * 0.88,
            stroke,
            size * 0.18,
        );
    }

    /// Checkmark icon
    pub fn check(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.36;
        let stroke = Stroke::new(2.0_f32, color);
        let p1 = Pos2::new(center.x - s, center.y + s * 0.05);
        let p2 = Pos2::new(center.x - s * 0.2, center.y + s * 0.8);
        let p3 = Pos2::new(center.x + s, center.y - s * 0.65);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p3], stroke);
    }

    /// Folder icon
    pub fn folder(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.44;
        let stroke = Stroke::new(1.6_f32, color);
        let left = center.x - s;
        let right = center.x + s;
        let top = center.y - s * 0.7;
        let bot = center.y + s * 0.7;
        let tab_mid_x = center.x - s * 0.15;
        let body_top = center.y - s * 0.35;

        painter.line_segment([Pos2::new(left, bot), Pos2::new(left, top)], stroke);
        painter.line_segment([Pos2::new(left, top), Pos2::new(tab_mid_x, top)], stroke);
        painter.line_segment(
            [
                Pos2::new(tab_mid_x, top),
                Pos2::new(center.x + s * 0.05, body_top),
            ],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(center.x + s * 0.05, body_top),
                Pos2::new(right, body_top),
            ],
            stroke,
        );
        painter.line_segment([Pos2::new(right, body_top), Pos2::new(right, bot)], stroke);
        painter.line_segment([Pos2::new(right, bot), Pos2::new(left, bot)], stroke);
    }

    /// Downward arrow (Download speed)
    pub fn arrow_down(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.42;
        let stroke = Stroke::new(1.6_f32, color);
        let top = Pos2::new(center.x, center.y - s);
        let bot = Pos2::new(center.x, center.y + s);
        painter.line_segment([top, bot], stroke);
        painter.line_segment(
            [bot, Pos2::new(center.x - s * 0.65, center.y + s * 0.2)],
            stroke,
        );
        painter.line_segment(
            [bot, Pos2::new(center.x + s * 0.65, center.y + s * 0.2)],
            stroke,
        );
    }

    /// Upward arrow (Upload speed)
    pub fn arrow_up(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.42;
        let stroke = Stroke::new(1.6_f32, color);
        let top = Pos2::new(center.x, center.y - s);
        let bot = Pos2::new(center.x, center.y + s);
        painter.line_segment([bot, top], stroke);
        painter.line_segment(
            [top, Pos2::new(center.x - s * 0.65, center.y - s * 0.2)],
            stroke,
        );
        painter.line_segment(
            [top, Pos2::new(center.x + s * 0.65, center.y - s * 0.2)],
            stroke,
        );
    }

    /// Copy icon (two crisp overlapping sheets)
    pub fn copy(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.42;
        let stroke = Stroke::new(1.35_f32, color);
        let front = Rect::from_min_max(
            Pos2::new(center.x - s, center.y - s * 0.35),
            Pos2::new(center.x + s * 0.35, center.y + s),
        );
        painter.rect_stroke(
            front,
            CornerRadius::same(2),
            stroke,
            eframe::egui::StrokeKind::Middle,
        );

        let b_left = center.x - s * 0.35;
        let b_top = center.y - s;
        let b_right = center.x + s;
        let b_bot = center.y + s * 0.35;
        painter.line_segment(
            [Pos2::new(b_left, front.top()), Pos2::new(b_left, b_top)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(b_left, b_top), Pos2::new(b_right, b_top)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(b_right, b_top), Pos2::new(b_right, b_bot)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(b_right, b_bot), Pos2::new(front.right(), b_bot)],
            stroke,
        );
    }

    /// 4-point star / sparkle (Select fastest server)
    pub fn star(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let r_out = size * 0.45;
        let r_in = size * 0.17;
        let stroke = Stroke::new(1.6_f32, color);
        let pts = [
            Pos2::new(center.x, center.y - r_out),
            Pos2::new(center.x + r_in, center.y - r_in),
            Pos2::new(center.x + r_out, center.y),
            Pos2::new(center.x + r_in, center.y + r_in),
            Pos2::new(center.x, center.y + r_out),
            Pos2::new(center.x - r_in, center.y + r_in),
            Pos2::new(center.x - r_out, center.y),
            Pos2::new(center.x - r_in, center.y - r_in),
        ];
        for i in 0..pts.len() {
            painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
        }
    }

    /// QR Code icon (3 corner finder squares + data dot)
    pub fn qr(painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let s = size * 0.42;
        let q = s * 0.72;
        let stroke = Stroke::new(1.3_f32, color);

        // Top-left finder
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(center.x - s, center.y - s),
                Pos2::new(center.x - s + q, center.y - s + q),
            ),
            CornerRadius::same(1),
            stroke,
            eframe::egui::StrokeKind::Middle,
        );
        // Top-right finder
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(center.x + s - q, center.y - s),
                Pos2::new(center.x + s, center.y - s + q),
            ),
            CornerRadius::same(1),
            stroke,
            eframe::egui::StrokeKind::Middle,
        );
        // Bottom-left finder
        painter.rect_stroke(
            Rect::from_min_max(
                Pos2::new(center.x - s, center.y + s - q),
                Pos2::new(center.x - s + q, center.y + s),
            ),
            CornerRadius::same(1),
            stroke,
            eframe::egui::StrokeKind::Middle,
        );
        // Bottom-right modules
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(center.x + s - q, center.y + s - q),
                Pos2::new(center.x + s - q * 0.4, center.y + s - q * 0.4),
            ),
            CornerRadius::ZERO,
            color,
        );
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(center.x + s - q * 0.3, center.y + s - q * 0.3),
                Pos2::new(center.x + s, center.y + s),
            ),
            CornerRadius::ZERO,
            color,
        );
    }
}

fn draw_arc_with_arrow(
    painter: &Painter,
    center: Pos2,
    r: f32,
    start_a: f32,
    end_a: f32,
    stroke: Stroke,
    head_len: f32,
) {
    let n = 14;
    let mut prev = Pos2::new(center.x + r * start_a.cos(), center.y + r * start_a.sin());
    for i in 1..=n {
        let a = start_a + (i as f32 / n as f32) * (end_a - start_a);
        let pt = Pos2::new(center.x + r * a.cos(), center.y + r * a.sin());
        painter.line_segment([prev, pt], stroke);
        prev = pt;
    }

    let tip = prev;
    let tx = -end_a.sin();
    let ty = end_a.cos();
    let nx = end_a.cos();
    let ny = end_a.sin();

    let wing1 = Pos2::new(
        tip.x - tx * head_len + nx * head_len * 0.75,
        tip.y - ty * head_len + ny * head_len * 0.75,
    );
    let wing2 = Pos2::new(
        tip.x - tx * head_len - nx * head_len * 0.85,
        tip.y - ty * head_len - ny * head_len * 0.85,
    );
    painter.line_segment([tip, wing1], stroke);
    painter.line_segment([tip, wing2], stroke);
}
