use std::sync::atomic::Ordering;

use bitcoin_genealogy_explorer::{Analysis, Ancestry, FetchPhase, HistoryIssue, HistoryStatus};
use eframe::egui::{self, RichText, vec2};

use super::{
    DisplayOptions, DisplayTimeZone, analysis_statistics,
    graph_view::GraphView,
    layer_worker::LayerTrace,
    output_format::{number, quantity},
    theme,
};

const MIN_INSPECTOR_WIDTH: f32 = 278.0;
const MAX_INSPECTOR_WIDTH: f32 = 400.0;
const MIN_GRAPH_WIDTH: f32 = 504.0;

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    draft_address: &str,
    view: &mut GraphView,
    trace: &LayerTrace,
    statistics_open: &mut bool,
    display: DisplayOptions<'_>,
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
        HistoryStatus::Interrupted(issue @ HistoryIssue::Cancelled) => history_issue(issue),
        HistoryStatus::Interrupted(issue) => {
            format!("Abruf der Historie unterbrochen. {}", history_issue(issue))
        }
    };
    let requested_layer = theme::panel(theme::SURFACE)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if can_trace && !graph.nodes().is_empty() {
                    let requested = match trace {
                        LayerTrace::Idle => layer_controls(ui, graph),
                        LayerTrace::Running {
                            layer,
                            cancelled,
                            activity,
                        } => {
                            ui.label(format!("Layer {} wird untersucht …", number(*layer)));
                            if cancelled.load(Ordering::Relaxed) {
                                ui.weak("Abbruch angefordert …");
                            } else if ui.button("Abbrechen").clicked() {
                                cancelled.store(true, Ordering::Relaxed);
                                ui.ctx().request_repaint();
                            }
                            let activity = *activity.lock().expect("layer activity lock");
                            if let Some(progress) = activity.progress {
                                ui.label(format!(
                                    "{} von {} bearbeitet · {} davon offen",
                                    number(progress.processed),
                                    quantity(progress.total, "Output", "Outputs"),
                                    number(progress.unresolved),
                                ));
                            }
                            if !cancelled.load(Ordering::Relaxed)
                                && let Some(phase) = activity.fetch
                            {
                                ui.weak(match phase {
                                    FetchPhase::InputList => "Input-Liste wird abgerufen …",
                                    FetchPhase::PredecessorTransaction => {
                                        "Vorgängertransaktion wird abgerufen …"
                                    }
                                    FetchPhase::PredecessorBlockPosition => {
                                        "Blockposition des Vorgängers wird geprüft …"
                                    }
                                });
                            }
                            None
                        }
                        LayerTrace::Unavailable => {
                            ui.colored_label(
                                theme::ERROR,
                                "Die Layer-Untersuchung ist nicht verfügbar.",
                            );
                            None
                        }
                    };
                    show_path_status(ui, graph);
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

    if !can_trace && !graph.nodes().is_empty() {
        ui.colored_label(
            theme::ACCENT,
            "Vorläufiger Layer 0 · Rückverfolgung gesperrt.",
        );
    }

    workspace(ui, analysis, view, trace, statistics_open, display);
    requested_layer
}

fn workspace(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    view: &mut GraphView,
    trace: &LayerTrace,
    statistics_open: &mut bool,
    display: DisplayOptions<'_>,
) {
    let width = ui.available_width();
    let height = ui.available_height().max(88.0);
    let columns_width = width - ui.spacing().item_spacing.x;
    let inspector_width = (columns_width - MIN_GRAPH_WIDTH).min(MAX_INSPECTOR_WIDTH);
    let has_graph = !analysis.graph().nodes().is_empty();
    let compact = inspector_width < MIN_INSPECTOR_WIDTH;
    let single_pane = compact || (!has_graph && !*statistics_open);
    ui.horizontal_top(|ui| {
        let graph_width = if single_pane {
            width
        } else {
            columns_width - inspector_width
        };
        ui.allocate_ui_with_layout(
            vec2(graph_width, height),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let target = view.show_toolbar(ui, analysis.graph(), compact, statistics_open);
                if has_graph {
                    view.show(ui, analysis, compact, target, display);
                } else if analysis.can_trace() {
                    empty(
                        ui,
                        "Keine historischen Treffer.",
                        "Für diese Adresse wurden am Stichtag keine Outputs gefunden.",
                    );
                } else {
                    empty(
                        ui,
                        "Adresshistorie offen",
                        "Versuche es mit «Neue Analyse starten» erneut.",
                    );
                }
                if compact && *statistics_open {
                    analysis_statistics::show_modal(
                        ui,
                        analysis,
                        trace,
                        statistics_open,
                        display.time_zone,
                    );
                }
            },
        );
        if !single_pane {
            ui.allocate_ui_with_layout(
                vec2(inspector_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if *statistics_open {
                        statistics_panel(ui, analysis, trace, display.time_zone);
                    } else if has_graph {
                        theme::panel(theme::SURFACE).show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            view.show_details(ui, analysis, false, display);
                        });
                    }
                },
            );
        }
    });
}

fn statistics_panel(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    trace: &LayerTrace,
    time_zone: &DisplayTimeZone,
) {
    theme::panel(theme::SURFACE).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        analysis_statistics::show(ui, analysis, trace, false, time_zone);
    });
}

fn empty(ui: &mut egui::Ui, title: &str, message: &str) {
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
            .add(theme::primary(&format!(
                "Layer {} untersuchen",
                number(layer)
            )))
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
                if ui
                    .button(format!("Layer {} untersuchen", number(layer)))
                    .clicked()
                {
                    requested_layer = Some(layer);
                    ui.close();
                }
            }
        });
    }
    requested_layer
}

fn show_path_status(ui: &mut egui::Ui, graph: &Ancestry) {
    if graph.paths_complete() {
        ui.label(
            RichText::new("Abstammungspfade vollständig")
                .strong()
                .color(theme::SUCCESS),
        );
    } else {
        ui.weak("Abstammungspfade offen");
    }
}

pub(super) fn history_issue(issue: HistoryIssue) -> String {
    match issue {
        HistoryIssue::Cancelled => "Abruf der Historie abgebrochen.".to_owned(),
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
    }
}
