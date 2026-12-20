use std::sync::atomic::{AtomicBool, Ordering};

use bitcoin_genealogy_explorer::{
    Analysis, Ancestry, HistoryIssue, HistoryStatus, LayerInputProgress,
};
use eframe::egui::{self, RichText, vec2};

use super::{
    DisplayOptions, DisplayTimeZone, analysis_statistics,
    browser::Link,
    graph_view::GraphView,
    layer_worker::{LayerTrace, TraceTarget},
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
) -> (Option<TraceTarget>, Option<Link>) {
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
            if let LayerTrace::Running {
                layer,
                target,
                cancelled,
                progress,
            } = trace
            {
                show_layer_progress(ui, *layer, *target, cancelled, *progress);
                return None;
            }
            ui.horizontal_wrapped(|ui| {
                let route_changed = matches!(trace, LayerTrace::RouteChanged);
                if route_changed {
                    ui.weak("Netzwerkroute geändert. Starte eine neue Analyse für weitere Abrufe.");
                }
                if can_trace && !graph.nodes().is_empty() {
                    let requested = if route_changed {
                        None
                    } else if matches!(trace, LayerTrace::Unavailable) {
                        ui.colored_label(
                            theme::ERROR,
                            "Die Layer-Untersuchung ist nicht verfügbar.",
                        );
                        None
                    } else {
                        layer_controls(ui, graph, display.can_fetch)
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

    let (requested_node, link) = workspace(ui, analysis, view, trace, statistics_open, display);
    let target = requested_node
        .map(TraceTarget::Node)
        .or(requested_layer.map(TraceTarget::Layer));
    (target, link)
}

fn show_layer_progress(
    ui: &mut egui::Ui,
    layer: usize,
    target: TraceTarget,
    cancelled: &AtomicBool,
    progress: Option<LayerInputProgress>,
) {
    let progress = progress.unwrap_or_default();
    let subject = match target {
        TraceTarget::Layer(_) => format!("Layer {}", number(layer)),
        TraceTarget::Node(_) => format!("Knoten in Layer {}", number(layer)),
    };
    let fraction = progress
        .total
        .map(|total| progress.processed as f32 / total.max(1) as f32);
    let count = if let Some(total) = progress.total {
        format!(
            "{} von {} bearbeitet",
            number(progress.processed),
            quantity(total, "Input", "Inputs"),
        )
    } else {
        format!(
            "{} bearbeitet · Gesamtzahl wird ermittelt",
            quantity(progress.processed, "Input", "Inputs"),
        )
    };
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui.button("Abbrechen").clicked() && !cancelled.swap(true, Ordering::Relaxed) {
                ui.ctx().request_repaint();
            }
            ui.vertical(|ui| {
                let label = ui
                    .horizontal_wrapped(|ui| {
                        let label = ui
                            .label(RichText::new(format!("{subject} wird untersucht …")).strong());
                        ui.weak(count);
                        if progress.unresolved > 0 {
                            ui.weak(format!("{} davon offen", number(progress.unresolved)));
                        }
                        if progress.unavailable_outputs > 0 {
                            ui.weak(format!(
                                "Input-Liste fehlt für {}",
                                quantity(progress.unavailable_outputs, "Output", "Outputs"),
                            ));
                        }
                        if cancelled.load(Ordering::Relaxed) {
                            ui.weak("Abbruch angefordert …");
                        }
                        label
                    })
                    .inner;
                theme::progress_bar(ui, fraction).labelled_by(label.id);
            });
        },
    );
}

fn workspace(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    view: &mut GraphView,
    trace: &LayerTrace,
    statistics_open: &mut bool,
    display: DisplayOptions<'_>,
) -> (Option<usize>, Option<Link>) {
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
        let (requested_node, compact_link) = ui
            .allocate_ui_with_layout(
                vec2(graph_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    let target = view.show_toolbar(ui, analysis.graph(), compact, statistics_open);
                    let graph_action = if has_graph {
                        view.show(ui, analysis, compact, target, display)
                    } else {
                        if analysis.can_trace() {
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
                        (None, None)
                    };
                    if compact && *statistics_open {
                        analysis_statistics::show_modal(
                            ui,
                            analysis,
                            trace,
                            statistics_open,
                            display.time_zone,
                        );
                    }
                    graph_action
                },
            )
            .inner;
        let link = if single_pane {
            compact_link
        } else {
            ui.allocate_ui_with_layout(
                vec2(inspector_width, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if *statistics_open {
                        statistics_panel(ui, analysis, trace, display.time_zone);
                        None
                    } else {
                        theme::panel(theme::SURFACE)
                            .show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                view.show_details(ui, analysis, false, display).1
                            })
                            .inner
                    }
                },
            )
            .inner
        };
        (requested_node, link)
    })
    .inner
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

fn layer_controls(ui: &mut egui::Ui, graph: &Ancestry, can_fetch: bool) -> Option<usize> {
    let mut requested_layer = None;
    let next = graph.next_layer();
    if let Some(layer) = next
        && ui
            .add_enabled(
                can_fetch,
                theme::primary(&format!("Layer {} untersuchen", number(layer))),
            )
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
        if can_fetch {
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
        } else {
            ui.add_enabled(false, egui::Button::new("Offene Layer"));
        }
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
