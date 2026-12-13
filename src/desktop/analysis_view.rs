use std::collections::HashMap;

use bitcoin_genealogy_explorer::{Analysis, Ancestry, HistoryIssue, HistoryStatus, Node, OutputId};
use eframe::egui::{self, RichText, vec2};

use super::{graph_view::GraphView, output_details, theme};

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    draft_address: &str,
    view: &mut GraphView,
    labels: &HashMap<OutputId, &'static str>,
) -> Option<usize> {
    let graph = analysis.graph();
    let can_trace = analysis.can_trace();
    if draft_address != analysis.address() {
        ui.horizontal(|ui| {
            ui.weak("Angezeigte Analyse");
            ui.add(egui::Label::new(RichText::new(analysis.address()).monospace()).truncate());
        });
    }

    let history = match analysis.history_status() {
        HistoryStatus::CompleteAccordingToSource => {
            "Historie vollständig gemäss Datenquelle.".to_owned()
        }
        HistoryStatus::Unverifiable(issue) => format!(
            "Vollständigkeit der Historie nicht überprüfbar. {}",
            history_issue(issue)
        ),
        HistoryStatus::Interrupted(issue) => {
            format!("Abruf der Historie unterbrochen. {}", history_issue(issue))
        }
        HistoryStatus::Superseded => {
            "Der Stichtagsblock wurde durch eine Reorganisation verdrängt.".to_owned()
        }
    };
    let requested_layer = theme::panel(theme::SURFACE)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if can_trace && !graph.nodes().is_empty() {
                    let requested = layer_controls(ui, graph);
                    ui.add_space(4.0);
                    ui.label(RichText::new(history).small().color(theme::MUTED));
                    requested
                } else {
                    ui.colored_label(
                        if can_trace {
                            theme::MUTED
                        } else {
                            theme::ACCENT
                        },
                        history,
                    );
                    None
                }
            })
            .inner
        })
        .inner;

    if graph.nodes().is_empty() {
        if can_trace {
            empty(
                ui,
                "Keine historischen Treffer.",
                "Für diese Adresse wurden am Stichtag keine Outputs gefunden.",
            );
        } else {
            empty(
                ui,
                "Adresshistorie offen",
                "Lade die Historie erneut, um die Abdeckung am Stichtag zu prüfen.",
            );
        }
        return None;
    }
    if !can_trace {
        ui.colored_label(
            theme::ACCENT,
            "Vorläufiger Layer 0 · Rückverfolgung gesperrt.",
        );
    }

    let label = |node: &Node| {
        labels.get(&node.output.id).copied().unwrap_or({
            if node.output.coinbase {
                "Coinbase"
            } else if node.is_root {
                "Ausgangs-Output"
            } else {
                "Output"
            }
        })
    };
    workspace(ui, graph, view, &label);
    requested_layer
}

fn workspace(
    ui: &mut egui::Ui,
    graph: &Ancestry,
    view: &mut GraphView,
    label: &impl Fn(&Node) -> &'static str,
) {
    let width = ui.available_width();
    let height = ui.available_height().max(88.0);
    let inspector_width = if width >= 790.0 { 278.0 } else { 0.0 };
    let compact = inspector_width == 0.0;
    ui.horizontal_top(|ui| {
        let graph_width = if compact {
            width
        } else {
            width - inspector_width - ui.spacing().item_spacing.x
        };
        ui.allocate_ui_with_layout(
            vec2(graph_width, height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                view.show(ui, graph, label, compact);
            },
        );
        if !compact {
            ui.allocate_ui_with_layout(
                vec2(inspector_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    theme::panel(theme::SURFACE).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        output_details::show(
                            ui,
                            view.selected(graph).map(|node| (node, label(node))),
                        );
                    });
                },
            );
        }
    });
}

pub(super) fn empty(ui: &mut egui::Ui, title: &str, message: &str) {
    theme::panel(theme::CANVAS).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.32).max(0.0));
            ui.heading(title);
            ui.weak(message);
        });
    });
}

fn layer_controls(ui: &mut egui::Ui, graph: &Ancestry) -> Option<usize> {
    let mut requested_layer = None;
    let next = graph.next_layer();
    if let Some(layer) = next
        && ui
            .add(theme::primary(&format!("Layer {layer} untersuchen")))
            .clicked()
    {
        requested_layer = Some(layer);
    }
    let other_layers: Vec<_> = graph
        .open_layers()
        .into_iter()
        .filter(|&layer| Some(layer) != next)
        .collect();
    if !other_layers.is_empty() {
        ui.menu_button("Offene Layer", |ui| {
            for layer in other_layers {
                if ui.button(format!("Layer {layer} untersuchen")).clicked() {
                    requested_layer = Some(layer);
                    ui.close();
                }
            }
        });
    }
    if graph.paths_complete() {
        ui.label(
            RichText::new("Abstammungspfade vollständig")
                .strong()
                .color(theme::SUCCESS),
        );
    } else {
        ui.weak("Abstammungspfade offen");
    }
    requested_layer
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
