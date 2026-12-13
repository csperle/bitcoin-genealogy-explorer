use std::collections::HashMap;

use bitcoin_genealogy_explorer::{
    AddressHistorySource, Analysis, ChainCutoff, MainnetAddressError, OutputId, Source,
};
use eframe::egui;

mod analysis_view;
mod graph_layout;
mod graph_view;
mod output_details;
mod theme;

#[cfg(test)]
mod tests;

use graph_view::GraphView;

pub(crate) const APP_TITLE: &str = "Bitcoin Genealogy Explorer";
const LOAD_HISTORY: &str = "Historie laden";

pub(crate) struct DesktopConfig {
    pub(crate) initial_address: &'static str,
    pub(crate) cutoff: ChainCutoff,
    pub(crate) source_label: &'static str,
    pub(crate) output_labels: HashMap<OutputId, &'static str>,
}

pub(crate) struct ExplorerApp {
    config: DesktopConfig,
    address: String,
    analysis: Option<Analysis>,
    address_error: Option<MainnetAddressError>,
    graph_view: GraphView,
    history_source: Box<dyn AddressHistorySource>,
    ancestry_source: Box<dyn Source>,
}

impl ExplorerApp {
    pub(crate) fn new(
        config: DesktopConfig,
        history_source: Box<dyn AddressHistorySource>,
        ancestry_source: Box<dyn Source>,
    ) -> Self {
        Self {
            address: config.initial_address.to_owned(),
            config,
            analysis: None,
            address_error: None,
            graph_view: GraphView::default(),
            history_source,
            ancestry_source,
        }
    }

    fn load_history(&mut self) {
        let result = Analysis::load(
            &self.address,
            self.config.cutoff,
            self.history_source.as_mut(),
        );
        match result {
            Ok(analysis) => {
                self.address_error = None;
                self.graph_view = GraphView::default();
                self.graph_view.update_layout(analysis.graph());
                self.analysis = Some(analysis);
            }
            Err(error) => self.address_error = Some(error),
        }
    }

    fn address_form(&mut self, ui: &mut egui::Ui) {
        theme::panel(theme::SURFACE)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = ui.label(egui::RichText::new("Mainnet-Adresse").strong());
                let submitted = ui
                    .horizontal(|ui| {
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(
                                LOAD_HISTORY.to_owned(),
                                egui::TextStyle::Button.resolve(ui.style()),
                                theme::TEXT,
                            )
                            .size()
                            .x;
                        let button_width = text_width + 2.0 * ui.spacing().button_padding.x + 12.0;
                        let field_width =
                            ui.available_width() - button_width - ui.spacing().item_spacing.x;
                        let field = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.address)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text("Bitcoin-Adresse eingeben")
                                    .margin(egui::Margin::symmetric(8, 5))
                                    .min_size(egui::vec2(0.0, ui.spacing().interact_size.y))
                                    .desired_width(field_width),
                            )
                            .labelled_by(label.id);
                        if field.changed() {
                            self.address_error = None;
                        }
                        ui.add_sized(
                            [button_width, ui.spacing().interact_size.y],
                            theme::primary(LOAD_HISTORY),
                        )
                        .clicked()
                            || (field.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                    })
                    .inner;
                if submitted {
                    self.load_history();
                }
                if let Some(error) = &self.address_error {
                    let message = match error {
                        MainnetAddressError::InvalidAddress => "Ungültige Bitcoin-Adresse.",
                        MainnetAddressError::WrongNetwork => {
                            "Die Adresse gehört nicht zum Bitcoin Mainnet."
                        }
                    };
                    ui.colored_label(theme::ERROR, message);
                }
            });
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        theme::apply(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BACKGROUND).inner_margin(14))
            .show(ui, |ui| {
                let source = format!(
                    "{}  ·  Stichtag: Block {}",
                    self.config.source_label, self.config.cutoff.height
                );
                if ui.available_width() >= 540.0 {
                    ui.horizontal(|ui| {
                        ui.heading(APP_TITLE);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(source);
                        });
                    });
                } else {
                    ui.heading(APP_TITLE);
                    ui.weak(source);
                }
                ui.add_space(4.0);
                self.address_form(ui);
                ui.add_space(4.0);

                if let Some(analysis) = &mut self.analysis {
                    let requested_layer = analysis_view::show(
                        ui,
                        analysis,
                        self.address.trim(),
                        &mut self.graph_view,
                        &self.config.output_labels,
                    );
                    if let Some(layer) = requested_layer
                        && analysis.trace_layer(layer, self.ancestry_source.as_mut())
                    {
                        self.graph_view.update_layout(analysis.graph());
                        ui.ctx().request_repaint();
                    }
                } else {
                    analysis_view::empty(
                        ui,
                        "Noch keine Analyse",
                        "Lade die Historie einer Mainnet-Adresse, um ihre Ausgangs-Outputs zu sehen.",
                    );
                }
            });
    }
}
