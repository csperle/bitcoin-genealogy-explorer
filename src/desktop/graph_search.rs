use bitcoin_genealogy_explorer::Ancestry;
use eframe::egui::{self, Button, Frame, Popup, PopupCloseBehavior, ScrollArea, TextEdit, vec2};

use super::output_format;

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
    ) -> Option<usize> {
        let trigger = ui.button("Graphsuche");
        Popup::from_toggle_button_response(&trigger)
            .accessible_name("Graphsuche")
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(Frame::popup(ui.style()).inner_margin(10))
            .width(320.0)
            .gap(4.0)
            .show(|ui_popup| {
                ui_popup.set_style(ui.style().clone());
                let ui = ui_popup;
                let label = ui.label("Adresse oder TXID");
                let field = ui
                    .add(
                        TextEdit::singleline(&mut self.query)
                            .hint_text("Vollständigen Wert eingeben")
                            .font(egui::TextStyle::Monospace)
                            .margin(egui::Margin::symmetric(8, 5))
                            .min_size(vec2(0.0, ui.spacing().interact_size.y))
                            .desired_width(f32::INFINITY),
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
                                Button::selectable(selected == Some(index), label).truncate(),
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
                    && field.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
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
