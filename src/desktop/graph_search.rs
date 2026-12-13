use bitcoin_genealogy_explorer::Ancestry;
use eframe::egui::{
    self, Button, Frame, Popup, PopupCloseBehavior, ScrollArea, Stroke, TextEdit, vec2,
};

use super::{output_format, theme};

const POPUP_MARGIN: i8 = 12;

#[derive(Default)]
pub(super) struct GraphSearch {
    query: String,
    matches: Vec<usize>,
}

impl GraphSearch {
    pub(super) fn refresh(&mut self, graph: &Ancestry) {
        self.matches = graph.search_outputs(&self.query);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        graph: &Ancestry,
        selected: Option<usize>,
        toolbar_left: f32,
    ) -> Option<usize> {
        let popup_id = ui.make_persistent_id("graph_search");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let size = ui.spacing().interact_size.y;
        let trigger = ui.add(theme::toolbar_toggle("", open).min_size(vec2(size, size)));
        trigger.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, open, "Graphsuche")
        });
        let center = trigger.rect.center();
        let lens = center - vec2(1.5, 1.5);
        let stroke = Stroke::new(1.5, ui.style().interact(&trigger).fg_stroke.color);
        ui.painter().circle_stroke(lens, 5.0, stroke);
        ui.painter()
            .line_segment([lens + vec2(3.5, 3.5), center + vec2(6.5, 6.5)], stroke);
        let trigger = trigger.on_hover_text("Graphsuche · Adresse oder TXID");
        let popup_width = (trigger.rect.right() - toolbar_left).min(580.0);
        Popup::from_toggle_button_response(&trigger)
            .id(popup_id)
            .accessible_name("Graphsuche")
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(Frame::popup(ui.style()).inner_margin(POPUP_MARGIN))
            .align(egui::RectAlign::BOTTOM_END)
            .width(popup_width)
            .gap(4.0)
            .show(|popup_ui| {
                popup_ui.set_style(ui.style().clone());
                let ui = popup_ui;
                ui.set_width(popup_width - 2.0 * f32::from(POPUP_MARGIN));
                let label = ui.strong("Adresse oder TXID");
                let field = ui
                    .add(
                        TextEdit::singleline(&mut self.query)
                            .hint_text("Vollständige Adresse oder TXID eingeben")
                            .font(egui::TextStyle::Monospace)
                            .margin(egui::Margin::symmetric(8, 5))
                            .min_size(vec2(0.0, ui.spacing().interact_size.y))
                            .desired_width(f32::INFINITY)
                            .return_key(None),
                    )
                    .labelled_by(label.id);
                if trigger.clicked() {
                    field.request_focus();
                }
                if field.changed() {
                    self.refresh(graph);
                }
                if self.query.trim().is_empty() {
                    return None;
                }
                if self.matches.is_empty() {
                    ui.weak("Keine Treffer im geladenen Graphen.");
                    return None;
                }

                ui.separator();
                ui.weak(format!(
                    "{} Treffer",
                    output_format::number(self.matches.len())
                ));
                let mut target = None;
                let row_height = ui.spacing().interact_size.y;
                let mut results = ScrollArea::vertical().max_height(130.0);
                if field.changed() {
                    results = results.vertical_scroll_offset(0.0);
                }
                results.show_rows(ui, row_height, self.matches.len(), |ui, rows| {
                    for &index in &self.matches[rows] {
                        let output = &graph.nodes()[index].output;
                        let label = format!(
                            "Output #{} · Block {} · Position {}",
                            output.id.index,
                            output_format::number(output.block_height),
                            output.id.transaction.position,
                        );
                        let response = ui.push_id(index, |ui| {
                            ui.add_sized(
                                vec2(ui.available_width(), row_height),
                                Button::selectable(selected == Some(index), ())
                                    .left_text(label)
                                    .truncate(),
                            )
                        });
                        if response
                            .inner
                            .on_hover_ui(|ui| {
                                ui.label("Block-Hash");
                                ui.label(
                                    egui::RichText::new(hex::encode(
                                        output.id.transaction.block_hash,
                                    ))
                                    .monospace(),
                                );
                            })
                            .clicked()
                        {
                            target = Some(index);
                        }
                    }
                });
                if let &[index] = self.matches.as_slice()
                    && field.has_focus()
                    && ui.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    })
                {
                    target = Some(index);
                }
                if target.is_some() {
                    ui.close();
                }
                target
            })
            .and_then(|response| response.inner)
    }
}
