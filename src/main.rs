use bitcoin_genealogy_explorer::{
    AddressHistory, AddressHistorySource, Ancestry, HistoryIssue, HistoryStatus,
    MainnetAddressError, Source, load_address_history,
};
use eframe::egui;

mod example;
mod graph_view;

use example::ExampleSource;
use graph_view::GraphView;

const APP_TITLE: &str = "Bitcoin Genealogy Explorer";
const LOAD_HISTORY: &str = "Historie laden";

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
    address: String,
    analysis: Option<Result<Analysis, MainnetAddressError>>,
    history_source: Box<dyn AddressHistorySource>,
    ancestry_source: ExampleSource,
}

impl ExplorerApp {
    fn new() -> Self {
        Self::with_history_source(ExampleSource)
    }

    fn with_history_source(history_source: impl AddressHistorySource + 'static) -> Self {
        Self {
            address: example::ADDRESS.to_owned(),
            analysis: None,
            history_source: Box::new(history_source),
            ancestry_source: ExampleSource,
        }
    }

    fn load_history(&mut self) {
        let address = self.address.trim();
        let history = load_address_history(address, example::CUTOFF, self.history_source.as_mut());
        self.analysis = Some(history.map(|history| Analysis::new(address.to_owned(), history)));
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(APP_TITLE);
                ui.label(format!(
                    "Offline-Beispiel · Stichtag: Block {}",
                    example::CUTOFF.height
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
                    analysis.show(ui, self.address.trim(), &mut self.ancestry_source)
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

struct Analysis {
    address: String,
    status: HistoryStatus,
    can_trace: bool,
    graph: Ancestry,
    view: GraphView,
}

impl Analysis {
    fn new(address: String, history: AddressHistory) -> Self {
        let graph = history.starting_graph();
        let can_trace = graph.is_some();
        let graph = graph.unwrap_or_else(|| Ancestry::new(history.outputs));
        let view = GraphView::new(&graph);
        Self {
            address,
            status: history.status,
            can_trace,
            graph,
            view,
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, draft_address: &str, source: &mut impl Source) {
        ui.separator();
        if draft_address != self.address {
            ui.horizontal_wrapped(|ui| {
                ui.label("Adresshistorie für");
                ui.monospace(&self.address);
            });
        }

        match self.status {
            HistoryStatus::CompleteAccordingToSource => {
                ui.label("Historie vollständig gemäss Datenquelle.")
            }
            HistoryStatus::Unverifiable(issue) => ui.label(format!(
                "Vollständigkeit der Historie nicht überprüfbar. {}",
                history_issue(issue)
            )),
            HistoryStatus::Interrupted(issue) => ui.label(format!(
                "Abruf der Historie unterbrochen. {}",
                history_issue(issue)
            )),
            HistoryStatus::Superseded => {
                ui.label("Der Stichtagsblock wurde durch eine Reorganisation verdrängt.")
            }
        };

        if self.graph.nodes().is_empty() {
            if self.can_trace {
                ui.label("Keine historischen Treffer.");
            }
            return;
        }
        if !self.can_trace {
            ui.label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
        }
        self.view
            .show(ui, &mut self.graph, self.can_trace.then_some(source));
    }
}

fn history_issue(issue: HistoryIssue) -> String {
    match issue {
        HistoryIssue::Unavailable => "Keine Daten aus der Quelle verfügbar.".to_owned(),
        HistoryIssue::HttpStatus(code) => format!("Die Quelle meldet HTTP-Status {code}."),
        HistoryIssue::InvalidResponse => "Die Antwort der Quelle ist ungültig.".to_owned(),
        HistoryIssue::InconsistentHistory => {
            "Die Daten der Quelle sind widersprüchlich.".to_owned()
        }
        HistoryIssue::CoverageMismatch => {
            "Die Treffer stimmen nicht mit den Quellenstatistiken überein.".to_owned()
        }
        HistoryIssue::AmbiguousCursor => {
            "Die nächste Seite ist nicht eindeutig bestimmbar.".to_owned()
        }
        HistoryIssue::ChainChangedAboveCutoff => {
            "Die Kette oberhalb des Stichtags hat sich geändert.".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use bitcoin_genealogy_explorer::ChainCutoff;
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    struct HistoryFixture {
        calls: Rc<Cell<usize>>,
        status: Rc<Cell<HistoryStatus>>,
        with_outputs: bool,
    }

    impl AddressHistorySource for HistoryFixture {
        fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
            self.calls.set(self.calls.get() + 1);
            assert_eq!(cutoff, example::CUTOFF);
            assert_eq!(
                script_pubkey,
                hex::decode(format!("5220{}", "11".repeat(32))).unwrap()
            );
            let outputs = if self.with_outputs {
                example::graph()
                    .nodes()
                    .iter()
                    .map(|node| node.output)
                    .collect()
            } else {
                Vec::new()
            };
            AddressHistory {
                cutoff,
                outputs,
                status: self.status.get(),
            }
        }
    }

    fn harness(source: HistoryFixture) -> Harness<'static, ExplorerApp> {
        Harness::builder()
            .with_size(egui::vec2(850.0, 620.0))
            .build_eframe(|_| ExplorerApp::with_history_source(source))
    }

    #[test]
    fn validates_address_input_before_calling_the_source() {
        let calls = Rc::new(Cell::new(0));
        let mut app = harness(HistoryFixture {
            calls: Rc::clone(&calls),
            status: Rc::new(Cell::new(HistoryStatus::CompleteAccordingToSource)),
            with_outputs: true,
        });
        for (address, message) in [
            ("invalid", "Ungültige Bitcoin-Adresse."),
            (
                "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn",
                "Die Adresse gehört nicht zum Bitcoin Mainnet.",
            ),
        ] {
            app.get_by_role_and_label(egui::accesskit::Role::TextInput, "Mainnet-Adresse")
                .click();
            app.run();
            app.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            app.event(egui::Event::Text(address.to_owned()));
            app.run();
            app.key_press(egui::Key::Enter);
            app.run();
            app.get_by_label(message);
            assert_eq!(calls.get(), 0);
        }
    }

    #[test]
    fn displays_partial_roots_and_only_allows_tracing_after_coverage_is_confirmed() {
        let status = Rc::new(Cell::new(HistoryStatus::Interrupted(
            HistoryIssue::Unavailable,
        )));
        let mut app = harness(HistoryFixture {
            calls: Rc::new(Cell::new(0)),
            status: Rc::clone(&status),
            with_outputs: true,
        });
        for (coverage, message) in [
            (
                status.get(),
                "Abruf der Historie unterbrochen. Keine Daten aus der Quelle verfügbar.",
            ),
            (
                HistoryStatus::Unverifiable(HistoryIssue::CoverageMismatch),
                "Vollständigkeit der Historie nicht überprüfbar. Die Treffer stimmen nicht mit den Quellenstatistiken überein.",
            ),
        ] {
            status.set(coverage);
            app.get_by_label(LOAD_HISTORY).click();
            app.run();
            app.get_by_label(message);
            app.get_by_label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
            app.get_by_label("Ausgang A").click();
            app.run();
            app.get_by_label("Ausgang A · Output-Index 0 · Layer 0");
            app.get_by_label("Ausgang B");
            assert!(app.query_by_label("Nächsten Layer untersuchen").is_none());
            assert!(app.query_by_label("Offene Layer").is_none());
        }

        status.set(HistoryStatus::CompleteAccordingToSource);
        app.get_by_label(LOAD_HISTORY).click();
        app.run();
        app.get_by_label("Historie vollständig gemäss Datenquelle.");
        app.get_by_label("Ausgang A");
        app.get_by_label("Ausgang B");
        app.get_by_label("Nächsten Layer untersuchen").click();
        app.run();
        app.get_by_label("Gemeinsamer Vorfahr");
        assert!(app.query_by_label("Coinbase").is_none());
    }

    #[test]
    fn reports_no_historical_hits_only_for_confirmed_coverage() {
        let status = Rc::new(Cell::new(HistoryStatus::Unverifiable(
            HistoryIssue::Unavailable,
        )));
        let mut app = harness(HistoryFixture {
            calls: Rc::new(Cell::new(0)),
            status: Rc::clone(&status),
            with_outputs: false,
        });
        app.get_by_label(LOAD_HISTORY).click();
        app.run();
        app.get_by_label(
            "Vollständigkeit der Historie nicht überprüfbar. Keine Daten aus der Quelle verfügbar.",
        );
        assert!(app.query_by_label("Keine historischen Treffer.").is_none());
        assert!(app.query_by_label("Nächsten Layer untersuchen").is_none());

        status.set(HistoryStatus::CompleteAccordingToSource);
        app.get_by_label(LOAD_HISTORY).click();
        app.run();
        app.get_by_label("Keine historischen Treffer.");
        assert!(app.query_by_label("Nächsten Layer untersuchen").is_none());
    }
}
