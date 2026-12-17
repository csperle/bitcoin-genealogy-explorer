use bitcoin_genealogy_explorer::{Analysis, DatedCoinbase};
use chrono::{DateTime, Utc};
use eframe::egui::{self, Align, Color32, Layout, Rect, RichText, Sense, pos2, vec2};

use super::{
    display_time::DisplayTimeZone,
    layer_worker::LayerTrace,
    output_format::{UNKNOWN, age_at, btc, number},
    theme,
};

pub(super) fn toggle(ui: &mut egui::Ui, open: &mut bool) {
    if ui.add(theme::toolbar_toggle("Statistik", *open)).clicked() {
        *open = !*open;
    }
}

pub(super) fn show_modal(
    ui: &egui::Ui,
    analysis: &Analysis,
    trace: &LayerTrace,
    open: &mut bool,
    time_zone: &DisplayTimeZone,
) {
    let screen = ui.ctx().content_rect();
    let modal = egui::Modal::new(ui.scope_id().with("analysis_statistics"))
        .frame(theme::panel(theme::SURFACE))
        .show(ui.ctx(), |contents| {
            contents.set_style(ui.style().clone());
            contents.set_width((screen.width() - 52.0).min(410.0));
            contents.set_max_height(screen.height() - 58.0);
            show(contents, analysis, trace, true, time_zone)
        });
    *open = !(modal.inner || modal.should_close());
}

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    trace: &LayerTrace,
    dismissible: bool,
    time_zone: &DisplayTimeZone,
) -> bool {
    let closed = ui
        .horizontal(|ui| {
            ui.label(RichText::new("Analyse-Statistik").size(17.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let closed = dismissible && ui.button("Schliessen").clicked();
                if analysis.can_trace() && analysis.graph().paths_complete() {
                    ui.colored_label(theme::SUCCESS, "Vollständig");
                } else {
                    ui.colored_label(theme::ACCENT, "Vorläufig");
                }
                closed
            })
            .inner
        })
        .inner;
    ui.separator();
    ui.spacing_mut().interact_size.y = 18.0;
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();

    let statistics = analysis.statistics();
    let states = [
        (
            "Vollständig untersuchte Outputs",
            statistics.inspected,
            theme::HIGHLIGHTED_EDGE,
        ),
        (
            "Noch nicht untersuchte Outputs",
            statistics.pending,
            theme::GRAPH_EDGE,
        ),
        (
            "Nicht auflösbare Outputs",
            statistics.unresolved,
            theme::ACCENT,
        ),
        (
            "Coinbase-Outputs",
            statistics.coinbase_outputs,
            theme::SUCCESS,
        ),
    ];
    let active_layer = match trace {
        LayerTrace::Running { layer, .. } => number(layer),
        _ => "Keiner".to_owned(),
    };

    egui::ScrollArea::vertical()
        .id_salt("analysis_statistics")
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |columns| {
                summary(&mut columns[0], "Entdeckte Outputs", statistics.outputs);
                summary(&mut columns[1], "Graphkanten", statistics.edges);
            });

            ui.separator();
            row(
                ui,
                "Anzahl Ausgangs-Outputs",
                &number(statistics.root_outputs),
                None,
            );
            if statistics.root_outputs > 0 {
                let counts = statistics.root_spend_counts;
                row(ui, "Davon ausgegeben", &number(counts.spent), None);
                row(
                    ui,
                    "Noch verfügbar (UXTOs)",
                    &statistics
                        .unspent_sat
                        .map_or_else(|| UNKNOWN.to_owned(), btc),
                    None,
                );
                if counts.unknown > 0 {
                    row(ui, "Ausgabestatus unbekannt", &number(counts.unknown), None);
                }
                if counts.spent > 0 && counts.unspent > 0 {
                    row(
                        ui,
                        "Ausgabestatus am Stichtag",
                        "Teilweise ausgegeben",
                        None,
                    );
                }
            }

            ui.separator();
            ui.strong("Untersuchungsstand");
            if statistics.outputs > 0 {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                let mut counted = 0;
                for (_, count, color) in states {
                    let left =
                        rect.left() + rect.width() * (counted as f32 / statistics.outputs as f32);
                    counted += count;
                    let right =
                        rect.left() + rect.width() * (counted as f32 / statistics.outputs as f32);
                    if right > left {
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom())),
                            0.0,
                            color,
                        );
                    }
                }
            }
            for (label, count, color) in states {
                row(ui, label, &number(count), Some(color));
            }
            row(
                ui,
                "Offene Input-Referenzen",
                &number(statistics.open_inputs),
                None,
            );
            row(ui, "Laufender Untersuchungs-Layer", &active_layer, None);
            row(
                ui,
                "Tiefster erreichter Layer",
                &statistics
                    .deepest_layer
                    .map_or_else(|| "Keiner".to_owned(), number),
                None,
            );

            ui.separator();
            ui.strong("Graph");
            row(
                ui,
                "Historische Zahlungseingänge",
                &statistics
                    .received_sat
                    .map_or_else(|| UNKNOWN.to_owned(), btc),
                None,
            );
            row(
                ui,
                "Transaktionsvorkommen",
                &number(statistics.transactions),
                None,
            );
            row(
                ui,
                "Identifizierbare Adressen",
                &number(statistics.addresses),
                None,
            );

            theme::detail_section(ui, "Coinbase-Herkunft", false, |ui| {
                show_coinbase(ui, analysis, time_zone)
            });
        });
    closed
}

fn show_coinbase(ui: &mut egui::Ui, analysis: &Analysis, time_zone: &DisplayTimeZone) {
    let statistics = analysis.statistics();
    let total = statistics.coinbase_transactions;
    row(ui, "Coinbase-Transaktionen", &number(total), None);
    row(
        ui,
        "Coinbase-Blöcke",
        &number(statistics.coinbase_blocks),
        None,
    );
    let summary = analysis.coinbase_summary();
    let Some((lowest, highest)) = summary.block_heights else {
        return;
    };

    let distribution = &summary.distribution;
    ui.add_space(8.0);
    ui.strong("Blockzeit und Alter bei Analysestart");
    if let Some((oldest, youngest)) = summary.dated_origins {
        let reference = analysis.started_at().into();
        egui::Frame::new()
            .fill(theme::BACKGROUND)
            .corner_radius(6)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.columns(2, |columns| {
                    dated_origin(
                        &mut columns[0],
                        "Älteste Coinbase",
                        oldest,
                        reference,
                        time_zone,
                    );
                    dated_origin(
                        &mut columns[1],
                        "Jüngste Coinbase",
                        youngest,
                        reference,
                        time_zone,
                    );
                });
            });
    }
    if distribution.unknown_year > 0 {
        ui.weak(format!(
            "Blockzeit bekannt für {} von {} Vorkommen",
            number(total - distribution.unknown_year),
            number(total),
        ));
    }
    ui.add_space(4.0);
    row(ui, "Niedrigste Blockhöhe", &number(lowest), None);
    row(ui, "Höchste Blockhöhe", &number(highest), None);

    ui.add_space(8.0);
    ui.strong("Transaktionen nach UTC-Jahr");
    for (year, count) in &distribution.by_utc_year {
        distribution_row(ui, &year.to_string(), *count, total);
    }
    if distribution.unknown_year > 0 {
        distribution_row(ui, "Jahr unbekannt", distribution.unknown_year, total);
    }

    ui.add_space(8.0);
    ui.strong("Transaktionen nach Halving-Epoche");
    for (height, count) in &distribution.by_epoch_start {
        distribution_row(ui, &format!("Ab Block {}", number(height)), *count, total);
    }
}

fn dated_origin(
    ui: &mut egui::Ui,
    label: &str,
    origin: DatedCoinbase,
    reference: DateTime<Utc>,
    time_zone: &DisplayTimeZone,
) {
    let time = DateTime::from_timestamp(i64::from(origin.block_time), 0)
        .expect("every u32 Unix timestamp has a UTC date");
    ui.weak(label);
    let (date, clock_time) = time_zone.date_and_time(origin.block_time);
    ui.strong(date);
    ui.label(clock_time);
    ui.weak(format!("Block {}", number(origin.block_height)));
    ui.label(age_at(time, reference));
}

fn distribution_row(ui: &mut egui::Ui, label: &str, count: usize, total: usize) {
    row(ui, label, &number(count), None);
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    let fill_width = track.width() * (count as f32 / total as f32);
    ui.painter().rect_filled(track, 2.0, theme::GRAPH_GUIDE);
    ui.painter().rect_filled(
        Rect::from_min_size(track.min, vec2(fill_width, track.height())),
        2.0,
        theme::SUCCESS,
    );
    ui.add_space(3.0);
}

fn summary(ui: &mut egui::Ui, label: &str, value: usize) {
    ui.weak(label);
    ui.label(RichText::new(number(value)).size(25.0).strong());
}

fn row(ui: &mut egui::Ui, label: &str, value: &str, color: Option<Color32>) {
    ui.horizontal(|ui| {
        if let Some(color) = color {
            let (swatch, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().rect_filled(swatch, 1.0, color);
        }
        let value_width = ui
            .painter()
            .layout_no_wrap(
                value.to_owned(),
                egui::TextStyle::Body.resolve(ui.style()),
                theme::TEXT,
            )
            .size()
            .x;
        let label_width = ui.available_width() - value_width - ui.spacing().item_spacing.x;
        ui.allocate_ui_with_layout(
            vec2(label_width.max(0.0), ui.spacing().interact_size.y),
            Layout::left_to_right(Align::Center),
            |ui| ui.add(egui::Label::new(label).wrap()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.strong(value);
        });
    });
}
