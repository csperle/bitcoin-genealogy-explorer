use eframe::egui::{self, Color32, FontId, RichText, Stroke, TextStyle, vec2};

pub(super) const BACKGROUND: Color32 = Color32::from_rgb(15, 21, 26);
pub(super) const SURFACE: Color32 = Color32::from_rgb(23, 31, 38);
pub(super) const CANVAS: Color32 = Color32::from_rgb(14, 22, 29);
pub(super) const BORDER: Color32 = Color32::from_rgb(50, 65, 76);
pub(super) const TEXT: Color32 = Color32::from_rgb(231, 239, 244);
pub(super) const MUTED: Color32 = Color32::from_rgb(164, 183, 196);
pub(super) const ACCENT: Color32 = Color32::from_rgb(117, 226, 195);
pub(super) const AMBER: Color32 = Color32::from_rgb(246, 191, 113);
pub(super) const ERROR: Color32 = Color32::from_rgb(255, 154, 145);

pub(super) fn apply(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(23.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.0));

    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.error_fg_color = ERROR;
    visuals.warn_fg_color = AMBER;
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = CANVAS;
    visuals.selection.bg_fill = Color32::from_rgb(35, 91, 80);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for (widget, fill, stroke) in [
        (&mut visuals.widgets.inactive, SURFACE, BORDER),
        (
            &mut visuals.widgets.hovered,
            Color32::from_rgb(36, 53, 63),
            MUTED,
        ),
        (
            &mut visuals.widgets.active,
            Color32::from_rgb(39, 62, 69),
            ACCENT,
        ),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, stroke);
        widget.fg_stroke = Stroke::new(1.0, TEXT);
        widget.corner_radius = 6.into();
        widget.expansion = 0.0;
    }
    style.visuals = visuals;
}

pub(super) fn panel(fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(12)
}

pub(super) fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(BACKGROUND).strong())
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT))
}
