use std::collections::HashSet;

use eframe::egui::{
    self, Frame, Popup, PopupCloseBehavior, Role, ScrollArea, Shape, Stroke, WidgetInfo, vec2,
};

use super::{output_format, theme};

#[derive(Default)]
pub(super) struct GraphLayerFilter {
    hidden: HashSet<usize>,
}

impl GraphLayerFilter {
    pub(super) fn is_visible(&self, layer: usize) -> bool {
        !self.hidden.contains(&layer)
    }

    pub(super) fn reveal(&mut self, layer: usize) {
        self.hidden.remove(&layer);
    }

    pub(super) fn update_layer_count(&mut self, count: usize) {
        self.hidden.retain(|&layer| layer < count);
    }

    pub(super) fn hides_all(&self, count: usize) -> bool {
        count > 0 && self.hidden.len() == count
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, layer_count: usize) {
        let popup_id = ui.make_persistent_id("graph_layer_filter");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let filtered = !self.hidden.is_empty();
        let size = ui.spacing().interact_size.y;
        let trigger =
            ui.add(theme::toolbar_toggle("", open || filtered).min_size(vec2(size, size)));
        trigger.widget_info(|| {
            WidgetInfo::selected(Role::Button, true, open || filtered, "Layer filtern")
        });

        let center = trigger.rect.center();
        let color = ui.style().interact(&trigger).fg_stroke.color;
        ui.painter().add(Shape::closed_line(
            [
                (-7.0, -5.0),
                (7.0, -5.0),
                (2.0, 1.0),
                (2.0, 4.0),
                (-2.0, 6.0),
                (-2.0, 1.0),
            ]
            .map(|(x, y)| center + vec2(x, y))
            .to_vec(),
            Stroke::new(1.5, color),
        ));
        if filtered {
            ui.painter()
                .circle_filled(center + vec2(8.0, 6.0), 2.0, theme::ACCENT);
        }

        let trigger = trigger.on_hover_text("Layer filtern");
        Popup::from_toggle_button_response(&trigger)
            .id(popup_id)
            .accessible_name("Layer filtern")
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(Frame::popup(ui.style()).inner_margin(12))
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[egui::RectAlign::TOP_END])
            .gap(4.0)
            .show(|popup_ui| {
                popup_ui.set_style(ui.style().clone());
                popup_ui.spacing_mut().item_spacing.y = 4.0;
                popup_ui.set_width(184.0);
                popup_ui.strong("Sichtbare Layer");
                popup_ui.separator();
                let row_height = popup_ui.spacing().interact_size.y;
                ScrollArea::vertical().max_height(110.0).show_rows(
                    popup_ui,
                    row_height,
                    layer_count,
                    |ui, rows| {
                        for layer in rows {
                            let mut visible = self.is_visible(layer);
                            let checkbox = ui.checkbox(
                                &mut visible,
                                format!("Layer {}", output_format::number(layer)),
                            );
                            if checkbox.changed() {
                                if visible {
                                    self.reveal(layer);
                                } else {
                                    self.hidden.insert(layer);
                                }
                            }
                            if trigger.clicked() && layer == 0 {
                                checkbox.request_focus();
                            }
                        }
                    },
                );
                popup_ui.separator();
                if popup_ui
                    .add_enabled(
                        !self.hidden.is_empty(),
                        egui::Button::new("Alle Layer anzeigen"),
                    )
                    .clicked()
                {
                    self.hidden.clear();
                }
            });
    }
}
