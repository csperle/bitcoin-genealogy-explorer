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
) {
    ui.label(RichText::new("Output-Details").size(17.0).strong());
    ui.separator();
    if let Some((node, edges)) = selected {
        egui::ScrollArea::vertical()
            .id_salt(node.output.id)
            .auto_shrink([false, false])
            .show(ui, |ui| show_details(ui, analysis, node, edges, paths));
    } else {
        ui.weak("Wähle einen Output im Graphen aus.");
    }
}

fn show_details(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    node: &Node,
    edges: EdgeCounts,
    paths: Option<&PathStatistics>,
) {
    let output = &node.output;
    ui.label(
        RichText::new(output_format::short_identity(output))
            .monospace()
            .size(17.0)
            .strong(),
    );
    ui.weak(format!(
        "Output #{}  ·  Layer {}",
        number(output.id.index),
        number(node.layer)
    ));
    let role = output_format::node_role(node, paths.is_some_and(|paths| paths.roots.len() > 1));
    if !role.is_empty() {
        ui.weak(role);
    }
    ui.add_space(4.0);
    egui::CollapsingHeader::new("Output-Eigenschaften")
        .default_open(true)
        .show(ui, |ui| show_output(ui, analysis, node));
    egui::CollapsingHeader::new("Transaktion und Block")
        .show(ui, |ui| show_transaction(ui, analysis, node));
    egui::CollapsingHeader::new("Untersuchungsstatus")
        .default_open(true)
        .show(ui, |ui| show_inspection(ui, node, edges));
    egui::CollapsingHeader::new("Abstammungspfade")
        .default_open(true)
        .show(ui, |ui| {
            if let Some(paths) = paths {
                show_paths(ui, analysis, paths);
            }
        });
    egui::CollapsingHeader::new("Technische Details")
        .show(ui, |ui| show_technical_details(ui, node));
}

fn show_output(ui: &mut egui::Ui, analysis: &Analysis, node: &Node) {
    let output = &node.output;
    let metadata = &output.metadata;
    match metadata.address() {
        Some(address) => copyable(ui, "Bitcoin-Adresse", address.to_string()),
        None if metadata.script_pubkey.is_some() => {
            ui.weak("Keine zuordenbare Bitcoin-Adresse");
        }
        None => {
            ui.weak("Bitcoin-Adresse nicht verfügbar");
        }
    };
    field(
        ui,
        "Betrag",
        metadata
            .value_sat
            .map(|sat| {
                let unit = if sat == 1 { "Satoshi" } else { "Satoshis" };
                format!("{} · {} {unit}", output_format::btc(sat), number(sat))
            })
            .unwrap_or_else(|| UNKNOWN.to_owned()),
    );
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
        ui.label(format!(
            "{} von {} aufgelöst",
            number(edges.to_predecessors),
            quantity(inputs.len(), "Input", "Inputs"),
        ));
        for (index, input) in inputs.iter().enumerate() {
            if let Err(reason) = input.predecessor {
                let reason = match reason {
                    OpenReason::Unavailable => "nicht abrufbar",
                    OpenReason::Ambiguous => "mehrdeutig",
                    OpenReason::Inconsistent => "widersprüchlich",
                };
                ui.colored_label(theme::ACCENT, format!("Input {} · {reason}", number(index)));
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{}:{}",
                            hex::encode(input.previous.txid),
                            number(input.previous.index)
                        ))
                        .monospace(),
                    )
                    .wrap(),
                );
            }
        }
    }
}

fn show_paths(ui: &mut egui::Ui, analysis: &Analysis, paths: &PathStatistics) {
    let complete = analysis.can_trace() && analysis.graph().paths_complete();
    ui.weak(if complete {
        "Vollständig"
    } else {
        "Vorläufig"
    });
    field(ui, "Kürzester Pfad", path_length(paths.shortest));
    field(ui, "Längster Pfad", path_length(paths.longest));
    field(ui, "Bekannte Pfade", number(&paths.count));
    field(ui, "Erreichende Ausgangsknoten", number(paths.roots.len()));
    ui.collapsing("Pfade je Ausgangs-Output", |ui| {
        for root in &paths.roots {
            let start = &analysis.graph().nodes()[root.node_index].output;
            ui.strong(format!(
                "Output #{} · Block {} · Position {}",
                number(start.id.index),
                number(start.block_height),
                number(start.id.transaction.position)
            ));
            ui.add(egui::Label::new(RichText::new(hex::encode(start.txid)).monospace()).wrap());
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
    let mut text = egui::text::LayoutJob::default();
    for part in [
        RichText::new(label).strong(),
        RichText::new(format!("  {}", value.as_ref())),
    ] {
        part.append_to(
            &mut text,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    }
    ui.add(egui::Label::new(text).wrap());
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
        ui.label(RichText::new(label).strong());
        let action = format!("{label} kopieren");
        let button = ui.button("Kopieren");
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &action));
        if button.on_hover_text(action).clicked() {
            ui.ctx().copy_text(value.clone());
        }
    });
    ui.add(egui::Label::new(RichText::new(value).monospace()).wrap());
}
