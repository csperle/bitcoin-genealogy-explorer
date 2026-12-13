use std::collections::HashMap;

use bitcoin_genealogy_explorer::{
    AddressHistorySource, Analysis, ChainCutoff, MainnetAddressError, OutputId, Source,
};
use eframe::egui;

mod analysis_view;
mod graph_layout;
mod graph_view;
mod output_details;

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
    analysis: Option<Result<Analysis, MainnetAddressError>>,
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
        self.graph_view = GraphView::default();
        if let Ok(analysis) = &result {
            self.graph_view.update_layout(analysis.graph());
        }
        self.analysis = Some(result);
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(APP_TITLE);
                ui.label(format!(
                    "{} · Stichtag: Block {}",
                    self.config.source_label, self.config.cutoff.height
                ));
            });

            let submitted = ui
                .horizontal(|ui| {
                    let label = ui.label("Mainnet-Adresse");
                    let button_text = ui.painter().layout_no_wrap(
                        LOAD_HISTORY.to_owned(),
                        egui::TextStyle::Button.resolve(ui.style()),
                        ui.visuals().text_color(),
                    );
                    let button_width = button_text.size().x + 2.0 * ui.spacing().button_padding.x;
                    let field_width =
                        (ui.available_width() - button_width - ui.spacing().item_spacing.x)
                            .clamp(100.0, 530.0);
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.address)
                                .desired_width(field_width),
                        )
                        .labelled_by(label.id);
                    ui.button(LOAD_HISTORY).clicked()
                        || (field.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                })
                .inner;
            if submitted {
                self.load_history();
            }

            match &mut self.analysis {
                Some(Ok(analysis)) => {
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
                }
                Some(Err(error)) => {
                    let message = match error {
                        MainnetAddressError::InvalidAddress => "Ungültige Bitcoin-Adresse.",
                        MainnetAddressError::WrongNetwork => {
                            "Die Adresse gehört nicht zum Bitcoin Mainnet."
                        }
                    };
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                None => {}
            }
        });
    }
}
