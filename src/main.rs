use bitcoin_genealogy_explorer::Ancestry;
use eframe::egui;

mod example;
mod graph_view;

use example::ExampleSource;
use graph_view::GraphView;

const APP_TITLE: &str = "Bitcoin Genealogy Explorer";

fn main() -> eframe::Result {
    eframe::run_native(
        APP_TITLE,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_decorations(true)
                .with_inner_size([850.0, 620.0])
                .with_min_inner_size([500.0, 360.0]),
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(ExplorerApp::new()))),
    )
}

struct ExplorerApp {
    graph: Ancestry,
    source: ExampleSource,
    view: GraphView,
}

impl ExplorerApp {
    fn new() -> Self {
        let graph = example::graph();
        let view = GraphView::new(&graph);
        Self {
            graph,
            source: ExampleSource,
            view,
        }
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(APP_TITLE);
                ui.label("Beispielgraph");
            });
            self.view.show(ui, &mut self.graph, &mut self.source);
        });
    }
}
