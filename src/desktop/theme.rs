use eframe::egui::{self, Color32, FontId, RichText, Stroke, TextStyle, vec2};

pub(super) const BACKGROUND: Color32 = Color32::from_rgb(20, 27, 39);
pub(super) const SURFACE: Color32 = Color32::from_rgb(28, 38, 53);
pub(super) const CANVAS: Color32 = Color32::from_rgb(14, 21, 32);
pub(super) const BORDER: Color32 = Color32::from_rgb(56, 71, 92);
pub(super) const TEXT: Color32 = Color32::from_rgb(241, 244, 250);
pub(super) const MUTED: Color32 = Color32::from_rgb(182, 193, 210);
pub(super) const ACCENT: Color32 = Color32::from_rgb(255, 184, 102);
pub(super) const ACCENT_SURFACE: Color32 = Color32::from_rgb(61, 46, 37);
pub(super) const ROOT: Color32 = Color32::from_rgb(198, 182, 255);
pub(super) const ROOT_SURFACE: Color32 = Color32::from_rgb(69, 56, 101);
pub(super) const SUCCESS: Color32 = Color32::from_rgb(139, 226, 179);
pub(super) const SUCCESS_SURFACE: Color32 = Color32::from_rgb(25, 50, 46);
pub(super) const GRAPH_GUIDE: Color32 = Color32::from_rgb(35, 46, 63);
pub(super) const GRAPH_EDGE: Color32 = Color32::from_rgb(117, 134, 158);
pub(super) const HIGHLIGHTED_EDGE: Color32 = Color32::from_rgb(208, 196, 255);
pub(super) const SHARED_ANCESTOR: Color32 = Color32::from_rgb(130, 213, 244);
pub(super) const SHARED_ANCESTOR_SURFACE: Color32 = Color32::from_rgb(42, 82, 111);
pub(super) const SHARED_ROOT_SURFACE: Color32 = Color32::from_rgb(86, 67, 125);
pub(super) const SHARED_COINBASE_SURFACE: Color32 = Color32::from_rgb(43, 89, 73);
pub(super) const ERROR: Color32 = Color32::from_rgb(255, 154, 145);

const INPUT: Color32 = Color32::from_rgb(19, 27, 40);
const CONTROL: Color32 = Color32::from_rgb(25, 35, 51);
const ON_ACCENT: Color32 = Color32::from_rgb(38, 26, 14);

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
    visuals.warn_fg_color = ACCENT;
    visuals.hyperlink_color = ACCENT;
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.extreme_bg_color = INPUT;
    visuals.selection.bg_fill = ACCENT_SURFACE;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for (widget, fill, stroke) in [
        (&mut visuals.widgets.inactive, CONTROL, BORDER),
        (&mut visuals.widgets.hovered, GRAPH_GUIDE, MUTED),
        (&mut visuals.widgets.active, ACCENT_SURFACE, ACCENT),
        (&mut visuals.widgets.open, ACCENT_SURFACE, ACCENT),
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

pub(super) fn progress_bar(ui: &mut egui::Ui, fraction: Option<f32>) -> egui::Response {
    let indeterminate = fraction.is_none();
    let fraction = fraction.unwrap_or(0.0);
    ui.visuals_mut().extreme_bg_color = BORDER;
    let response = ui.add(
        egui::ProgressBar::new(fraction)
            .desired_width(ui.available_width())
            .desired_height(6.0)
            .animate(indeterminate)
            .fill(if fraction == 0.0 && !indeterminate {
                BORDER
            } else {
                ACCENT
            }),
    );
    if indeterminate {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.clear_numeric_value());
    }
    response
}

pub(super) fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(ON_ACCENT).strong())
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT))
}

pub(super) fn toolbar_toggle(text: &str, selected: bool) -> egui::Button<'_> {
    let button = egui::Button::new(text).selected(selected);
    if selected {
        button
            .fill(GRAPH_GUIDE)
            .stroke(Stroke::new(1.0, GRAPH_EDGE))
    } else {
        button
    }
}

pub(super) fn detail_section<T>(
    ui: &mut egui::Ui,
    title: &str,
    open: bool,
    content: impl FnOnce(&mut egui::Ui) -> T,
) -> Option<T> {
    ui.separator();
    egui::CollapsingHeader::new(RichText::new(title).strong())
        .default_open(open)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let result = content(ui);
            ui.add_space(4.0);
            result
        })
        .body_returned
}
