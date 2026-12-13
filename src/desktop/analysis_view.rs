use std::collections::HashMap;

use bitcoin_genealogy_explorer::{Analysis, Ancestry, HistoryIssue, HistoryStatus, Node, OutputId};
use eframe::egui::{self, vec2};

use super::{graph_view::GraphView, output_details};

pub(super) const NEXT_LAYER: &str = "Nächsten Layer untersuchen";

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    draft_address: &str,
    view: &mut GraphView,
    labels: &HashMap<OutputId, &'static str>,
) -> Option<usize> {
    let graph = analysis.graph();
    let can_trace = analysis.can_trace();
    ui.separator();
    if draft_address != analysis.address() {
        ui.horizontal_wrapped(|ui| {
            ui.label("Adresshistorie für");
            ui.monospace(analysis.address());
        });
    }

    match analysis.history_status() {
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

    if graph.nodes().is_empty() {
        if can_trace {
            ui.label("Keine historischen Treffer.");
        }
        return None;
    }
    if !can_trace {
        ui.label("Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
    }
    let requested_layer = ui
        .horizontal_wrapped(|ui| {
            let requested_layer = can_trace.then(|| layer_controls(ui, graph)).flatten();
            ui.label("Mausrad zoomt · Hintergrund ziehen verschiebt");
            requested_layer
        })
        .inner;
    ui.add_space(6.0);

    let available_height = ui.available_height();
    let details_height = (available_height * 0.30).clamp(90.0, 136.0);
    let canvas_size = vec2(
        ui.available_width(),
        (available_height - details_height).max(0.0),
    );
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
    let selected = view.show(ui, graph, canvas_size, &label);
    ui.add_space(8.0);
    output_details::show(ui, selected.map(|node| (node, label(node))));
    requested_layer
}

fn layer_controls(ui: &mut egui::Ui, graph: &Ancestry) -> Option<usize> {
    let mut requested_layer = None;
    let next = graph.next_layer();
    if let Some(layer) = next
        && ui
            .button(NEXT_LAYER)
            .on_hover_text(format!("Layer {layer}"))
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
        ui.label("Abstammungspfade vollständig");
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
