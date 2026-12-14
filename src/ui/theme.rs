use eframe::egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, Style, Visuals};

pub struct Theme {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub input_bg: Color32,
    pub border: Color32,
    pub border_hover: Color32,
    pub accent: Color32,
    pub accent_glow: Color32,
    pub green: Color32,
    pub green_glow: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub text_main: Color32,
    pub text_muted: Color32,
    pub text_dim: Color32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Color32::from_rgb(14, 16, 24),
            surface: Color32::from_rgb(24, 27, 39),
            surface_hover: Color32::from_rgb(32, 35, 50),
            surface_active: Color32::from_rgb(43, 45, 65),
            input_bg: Color32::from_rgb(18, 20, 30),
            border: Color32::from_rgb(43, 48, 65),
            border_hover: Color32::from_rgb(73, 76, 100),
            accent: Color32::from_rgb(155, 138, 251),
            accent_glow: Color32::from_rgba_unmultiplied(155, 138, 251, 30),
            green: Color32::from_rgb(88, 213, 168),
            green_glow: Color32::from_rgba_unmultiplied(88, 213, 168, 30),
            amber: Color32::from_rgb(241, 190, 105),
            red: Color32::from_rgb(246, 119, 137),
            text_main: Color32::from_rgb(242, 242, 249),
            text_muted: Color32::from_rgb(168, 171, 190),
            text_dim: Color32::from_rgb(129, 136, 159),
        }
    }
}

impl Theme {
    pub fn apply(&self, ctx: &eframe::egui::Context) {
        ctx.set_theme(eframe::egui::Theme::Dark);
        let mut fonts = eframe::egui::FontDefinitions::default();
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        for (name, file, family) in [
            ("segoe", "segoeui.ttf", FontFamily::Proportional),
            (
                "segoe-heading",
                "seguisb.ttf",
                FontFamily::Name("heading".into()),
            ),
        ] {
            if let Ok(bytes) = std::fs::read(std::path::Path::new(&root).join("Fonts").join(file)) {
                fonts.font_data.insert(
                    name.into(),
                    eframe::egui::FontData::from_owned(bytes).into(),
                );
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
        }
        let fallback = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .entry(FontFamily::Name("heading".into()))
            .or_insert(fallback);
        ctx.set_fonts(fonts);
        let mut visuals = Visuals::dark();
        visuals.panel_fill = self.bg;
        visuals.window_fill = self.surface;
        visuals.extreme_bg_color = self.input_bg;
        visuals.faint_bg_color = self.surface;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(10);

        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_muted);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

        visuals.widgets.inactive.bg_fill = self.surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_muted);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.border_hover);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

        visuals.widgets.active.bg_fill = self.surface_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        visuals.widgets.active.corner_radius = CornerRadius::same(8);

        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(155, 138, 251, 110);
        visuals.selection.stroke = Stroke::new(1.0_f32, self.text_main);

        ctx.set_visuals(visuals);

        let mut style: Style = (*ctx.style()).clone();
        style.spacing.item_spacing = eframe::egui::vec2(8.0, 8.0);
        style.spacing.window_margin = Margin::same(14);
        style.spacing.button_padding = eframe::egui::vec2(12.0, 7.0);
        style.spacing.scroll.bar_width = 5.0;
        style.spacing.scroll.floating = true;

        style.animation_time = 0.18;
        style.text_styles.insert(
            eframe::egui::TextStyle::Heading,
            FontId::new(23.0, FontFamily::Name("heading".into())),
        );
        style.text_styles.insert(
            eframe::egui::TextStyle::Body,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            eframe::egui::TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            eframe::egui::TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        );

        ctx.set_style(style);
    }
}
