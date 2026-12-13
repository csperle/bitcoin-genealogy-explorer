use bitcoin_genealogy_explorer::{
    Analysis, Inspection, Node, OpenReason, PathStatistics, SpendStatus,
};
use chrono::{DateTime, Utc};
use eframe::egui::{self, RichText};

use super::{
    graph_layout::EdgeCounts,
    output_format::{self, UNKNOWN, number, quantity},
    theme,
};

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    selected: Option<(&Node, EdgeCounts)>,
    paths: Option<&PathStatistics>,
    dismissible: bool,
) -> bool {
    let closed = ui
        .horizontal(|ui| {
            ui.label(RichText::new("Output-Details").size(17.0).strong());
            if dismissible {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button("Schliessen").clicked()
                })
                .inner
            } else {
                false
            }
        })
        .inner;
    ui.separator();
    if let Some((node, edges)) = selected {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::vertical()
            .id_salt(node.output.id)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show(ui, |ui| show_details(ui, analysis, node, edges, paths));
    } else {
        ui.weak("Wähle einen Output im Graphen aus.");
    }
    closed
}

fn show_details(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    node: &Node,
    edges: EdgeCounts,
    paths: Option<&PathStatistics>,
) {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.spacing_mut().interact_size.y = 24.0;
    show_summary(ui, node, paths.is_some_and(|paths| paths.roots.len() > 1));
    section(ui, "Output-Eigenschaften", true, |ui| {
        show_output(ui, analysis, node)
    });
    section(ui, "Transaktion und Block", false, |ui| {
        show_transaction(ui, analysis, node)
    });
    section(ui, "Untersuchungsstatus", true, |ui| {
        show_inspection(ui, node, edges)
    });
    section(ui, "Abstammungspfade", true, |ui| {
        if let Some(paths) = paths {
            show_paths(ui, analysis, paths);
        }
    });
    section(ui, "Technische Details", false, |ui| {
        show_technical_details(ui, node)
    });
}

fn show_summary(ui: &mut egui::Ui, node: &Node, shared: bool) {
    let output = &node.output;
    theme::panel(theme::BACKGROUND)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.weak(format!(
                "Output #{}  ·  Layer {}",
                number(output.id.index),
                number(node.layer)
            ));
            ui.label(
                RichText::new(output_format::short_identity(output))
                    .monospace()
                    .size(16.0)
                    .strong(),
            );
            let role = output_format::node_role(node, shared);
            if !role.is_empty() {
                ui.weak(role);
            }
            ui.add_space(3.0);
            if let Some(sat) = output.metadata.value_sat {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(output_format::btc(sat)).size(24.0).strong());
                    let unit = if sat == 1 { "Satoshi" } else { "Satoshis" };
                    ui.weak(format!("{} {unit}", number(sat)));
                });
            } else {
                field(ui, "Betrag", UNKNOWN);
            }
        });
    ui.add_space(4.0);
}

fn section(ui: &mut egui::Ui, title: &str, open: bool, content: impl FnOnce(&mut egui::Ui)) {
    ui.separator();
    egui::CollapsingHeader::new(RichText::new(title).strong())
        .default_open(open)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            content(ui);
            ui.add_space(4.0);
        });
}

fn show_output(ui: &mut egui::Ui, analysis: &Analysis, node: &Node) {
    let output = &node.output;
    let metadata = &output.metadata;
    field(ui, "Coinbase", if output.coinbase { "Ja" } else { "Nein" });
    field(
        ui,
        &format!(
            "Ausgabestatus am Stichtag (Block {})",
            number(analysis.cutoff().height)
        ),
        match node.spend_status() {
            SpendStatus::Spent => "Ausgegeben",
            SpendStatus::Unspent => "Nicht ausgegeben",
            SpendStatus::Unspendable => "Nachweislich nicht ausgebbar",
            SpendStatus::Overwritten => "Durch historisches Transaktionsvorkommen überschrieben",
            SpendStatus::Unknown => "Nicht zuverlässig bestimmbar",
        },
    );
    match metadata.address() {
        Some(address) => copyable(ui, "Bitcoin-Adresse", address.to_string()),
        None if metadata.script_pubkey.is_some() => {
            ui.weak("Keine zuordenbare Bitcoin-Adresse");
        }
        None => {
            ui.weak("Bitcoin-Adresse nicht verfügbar");
        }
    };
}

fn show_transaction(ui: &mut egui::Ui, analysis: &Analysis, node: &Node) {
    let output = &node.output;
    let metadata = &output.metadata;
    copyable(ui, "Transaktions-ID", hex::encode(output.txid));
    let input_count = metadata
        .input_count
        .or_else(|| node.inputs().map(<[_]>::len))
        .or(output.coinbase.then_some(1));
    field(
        ui,
        "Tatsächliche Transaktions-Inputs",
        optional_count(input_count),
    );
    field(
        ui,
        "Transaktions-Outputs",
        optional_count(metadata.output_count),
    );
    field(ui, "Blockhöhe", number(output.block_height));
    field(
        ui,
        "Transaktionsposition im Block",
        number(output.id.transaction.position),
    );
    let block_time = output_format::block_time(output);
    field(
        ui,
        "Blockdatum und -zeit",
        block_time
            .map(|time| time.format("%d.%m.%Y · %H:%M:%S UTC").to_string())
            .unwrap_or_else(|| UNKNOWN.to_owned()),
    );
    let reference: DateTime<Utc> = analysis.started_at().into();
    let age = block_time.map(|time| reference.signed_duration_since(time).num_seconds());
    field(
        ui,
        "Alter bei Analysestart",
        age.map(format_age).unwrap_or_else(|| UNKNOWN.to_owned()),
    );
}

fn show_technical_details(ui: &mut egui::Ui, node: &Node) {
    let output = &node.output;
    let metadata = &output.metadata;
    if let Some(script) = &metadata.script_pubkey {
        if script.is_empty() {
            field(ui, "Ausgabeskript", "Leer");
        } else {
            copyable(ui, "Ausgabeskript (Hex)", hex::encode(script.as_bytes()));
        }
    } else {
        field(ui, "Ausgabeskript", UNKNOWN);
    }
    field(ui, "Skripttyp", metadata.script_type().unwrap_or(UNKNOWN));
    copyable(
        ui,
        "Block-Hash",
        hex::encode(output.id.transaction.block_hash),
    );
}

fn show_inspection(ui: &mut egui::Ui, node: &Node, edges: EdgeCounts) {
    let (status, color) = match &node.inspection {
        Inspection::Pending => ("Noch nicht untersucht", theme::MUTED),
        Inspection::Coinbase => ("Coinbase-Endpunkt", theme::SUCCESS),
        Inspection::Unavailable => ("Transaktionsdaten nicht abrufbar", theme::ACCENT),
        Inspection::Inconsistent => ("Widersprüchliche Transaktionsdaten", theme::ACCENT),
        Inspection::Inputs(_) if node.inspection.is_complete() => ("Untersucht", theme::SUCCESS),
        Inspection::Inputs(_) => ("Offene Input-Referenzen", theme::ACCENT),
    };
    ui.colored_label(color, status);

    field(
        ui,
        "Kanten zu Vorgänger-Outputs",
        number(edges.to_predecessors),
    );
    field(ui, "Anliegende Graphkanten gesamt", number(edges.incident));
    if let Some(inputs) = node.inputs() {
        let resolution = ui.weak(format!(
            "{} von {} aufgelöst",
            number(edges.to_predecessors),
            quantity(inputs.len(), "Input", "Inputs"),
        ));
        if !inputs.is_empty() {
            let progress = edges.to_predecessors as f32 / inputs.len() as f32;
            ui.add(
                egui::ProgressBar::new(progress)
                    .desired_width(ui.available_width())
                    .desired_height(4.0)
                    .corner_radius(0)
                    .fill(color),
            )
            .labelled_by(resolution.id);
        }
        for (index, input) in inputs.iter().enumerate() {
            if let Err(reason) = input.predecessor {
                let reason = match reason {
                    OpenReason::Unavailable => "nicht abrufbar",
                    OpenReason::Ambiguous => "mehrdeutig",
                    OpenReason::Inconsistent => "widersprüchlich",
                };
                ui.colored_label(theme::ACCENT, format!("Input {} · {reason}", number(index)));
                identifier(
                    ui,
                    format!(
                        "{}:{}",
                        hex::encode(input.previous.txid),
                        number(input.previous.index)
                    ),
                );
            }
        }
    }
}

fn show_paths(ui: &mut egui::Ui, analysis: &Analysis, paths: &PathStatistics) {
    let complete = analysis.can_trace() && analysis.graph().paths_complete();
    if complete {
        ui.colored_label(theme::SUCCESS, "Vollständig");
    } else {
        ui.colored_label(theme::ACCENT, "Vorläufig");
    }
    field(ui, "Bekannte Pfade", number(&paths.count));
    field(ui, "Kürzester Pfad", path_length(paths.shortest));
    field(ui, "Längster Pfad", path_length(paths.longest));
    field(ui, "Erreichende Ausgangsknoten", number(paths.roots.len()));
    ui.collapsing("Pfade je Ausgangs-Output", |ui| {
        for (index, root) in paths.roots.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            let start = &analysis.graph().nodes()[root.node_index].output;
            ui.strong(format!(
                "Output #{} · Block {} · Position {}",
                number(start.id.index),
                number(start.block_height),
                number(start.id.transaction.position)
            ));
            identifier(ui, hex::encode(start.txid));
            ui.label(format!(
                "{} {} · kürzester {} · längster {}",
                number(&root.count),
                if root.count.bits() == 1 {
                    "Pfad"
                } else {
                    "Pfade"
                },
                path_length(root.shortest),
                path_length(root.longest)
            ));
        }
    });
}

fn field(ui: &mut egui::Ui, label: &str, value: impl AsRef<str>) {
    let value = value.as_ref();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), theme::MUTED)
            .size()
            .x
            + fonts
                .layout_no_wrap(value.to_owned(), font, theme::TEXT)
                .size()
                .x
    });
    if width + 2.0 * ui.spacing().item_spacing.x <= ui.available_width() {
        ui.horizontal(|ui| {
            ui.weak(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(value);
            });
        });
    } else {
        ui.weak(label);
        ui.add(egui::Label::new(value).wrap());
    }
}

fn optional_count(count: Option<usize>) -> String {
    count.map_or_else(|| UNKNOWN.to_owned(), number)
}

fn path_length(steps: usize) -> String {
    quantity(steps, "Schritt", "Schritte")
}

fn format_age(seconds: i64) -> String {
    let elapsed = seconds.unsigned_abs();
    let days = number(elapsed / 86_400);
    let hours = elapsed / 3_600 % 24;
    let minutes = elapsed / 60 % 60;
    if seconds < 0 {
        format!("{days} d {hours} h {minutes} min nach Analysestart")
    } else {
        format!("{days} d {hours} h {minutes} min")
    }
}

fn copyable(ui: &mut egui::Ui, label: &str, value: String) {
    ui.horizontal(|ui| {
        ui.weak(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let action = format!("{label} kopieren");
            let button = ui.button(RichText::new("Kopieren").small());
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &action));
            if button.on_hover_text(action).clicked() {
                ui.ctx().copy_text(value.clone());
            }
        });
    });
    egui::Frame::new()
        .fill(theme::BACKGROUND)
        .corner_radius(5)
        .inner_margin(6)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            identifier(ui, value);
        });
}

fn identifier(ui: &mut egui::Ui, value: String) {
    let mut text = egui::text::LayoutJob::simple(
        value,
        egui::TextStyle::Monospace.resolve(ui.style()),
        theme::TEXT,
        ui.available_width(),
    );
    text.wrap.break_anywhere = true;
    ui.add(egui::Label::new(text).wrap());
}
