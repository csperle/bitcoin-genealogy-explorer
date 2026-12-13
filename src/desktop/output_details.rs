use bitcoin_genealogy_explorer::{
    Analysis, Inspection, Node, OpenReason, PathStatistics, SpendStatus,
};
use chrono::{DateTime, Utc};
use eframe::egui::{self, RichText};

use super::{
    output_format::{self, UNKNOWN},
    theme,
};

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    selected: Option<(&Node, &str)>,
    paths: Option<&PathStatistics>,
) {
    ui.label(RichText::new("Output-Details").size(17.0).strong());
    ui.separator();
    if let Some((node, label)) = selected {
        egui::ScrollArea::vertical()
            .id_salt(node.output.id)
            .auto_shrink([false, false])
            .show(ui, |ui| show_details(ui, analysis, node, label, paths));
    } else {
        ui.weak("Wähle einen Output im Graphen aus.");
    }
}

fn show_details(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    node: &Node,
    label: &str,
    paths: Option<&PathStatistics>,
) {
    let output = &node.output;
    ui.label(RichText::new(label).size(19.0).strong());
    ui.weak(format!(
        "Output #{}  ·  Layer {}",
        output.id.index, node.layer
    ));

    show_inspection(ui, node);

    ui.add_space(4.0);
    ui.separator();
    let metadata = &output.metadata;
    match metadata.address() {
        Some(address) => {
            copyable(ui, "Bitcoin-Adresse", address.to_string());
        }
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
            .map(|sat| format!("{} · {sat} Satoshis", output_format::btc(sat)))
            .unwrap_or_else(|| UNKNOWN.to_owned()),
    );
    ui.separator();
    copyable(ui, "Transaktions-ID", hex::encode(output.txid));
    ui.weak(format!(
        "Block {}  ·  Position {}",
        output.block_height, output.id.transaction.position
    ));
    copyable(
        ui,
        "Block-Hash",
        hex::encode(output.id.transaction.block_hash),
    );
    ui.separator();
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
    field(ui, "Coinbase", if output.coinbase { "Ja" } else { "Nein" });

    field(
        ui,
        &format!(
            "Ausgabestatus am Stichtag (Block {})",
            analysis.cutoff().height
        ),
        match node.spend_status() {
            SpendStatus::Spent => "Ausgegeben",
            SpendStatus::Unspent => "Nicht ausgegeben",
            SpendStatus::Unspendable => "Nachweislich nicht ausgebbar",
            SpendStatus::Overwritten => "Durch historisches Transaktionsvorkommen überschrieben",
            SpendStatus::Unknown => "Nicht zuverlässig bestimmbar",
        },
    );
    let input_count = metadata
        .input_count
        .or_else(|| node.inputs().map(<[_]>::len))
        .or(output.coinbase.then_some(1));
    field(ui, "Transaktions-Inputs", optional_count(input_count));
    field(
        ui,
        "Transaktions-Outputs",
        optional_count(metadata.output_count),
    );
    field(
        ui,
        "Abstammungskanten",
        node.inputs()
            .map_or(0, |inputs| {
                inputs
                    .iter()
                    .filter(|input| input.predecessor.is_ok())
                    .count()
            })
            .to_string(),
    );

    if let Some(paths) = paths {
        show_paths(ui, analysis, paths);
    }
}

fn show_inspection(ui: &mut egui::Ui, node: &Node) {
    let (status, color) = match &node.inspection {
        Inspection::Pending => ("Noch nicht untersucht", theme::MUTED),
        Inspection::Coinbase => ("Coinbase-Endpunkt", theme::SUCCESS),
        Inspection::Unavailable => ("Transaktionsdaten nicht abrufbar", theme::ACCENT),
        Inspection::Inconsistent => ("Widersprüchliche Transaktionsdaten", theme::ACCENT),
        Inspection::Inputs(_) if node.inspection.is_complete() => ("Untersucht", theme::SUCCESS),
        Inspection::Inputs(_) => ("Offene Input-Referenzen", theme::ACCENT),
    };
    ui.colored_label(color, status);

    if let Some(inputs) = node.inputs() {
        let resolved = inputs
            .iter()
            .filter(|input| input.predecessor.is_ok())
            .count();
        ui.label(format!("{resolved} von {} Inputs aufgelöst", inputs.len()));
        for (index, input) in inputs.iter().enumerate() {
            if let Err(reason) = input.predecessor {
                let reason = match reason {
                    OpenReason::Unavailable => "nicht abrufbar",
                    OpenReason::Ambiguous => "mehrdeutig",
                    OpenReason::Inconsistent => "widersprüchlich",
                };
                ui.colored_label(theme::ACCENT, format!("Input {index} · {reason}"));
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{}:{}",
                            hex::encode(input.previous.txid),
                            input.previous.index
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
    ui.separator();
    let complete = analysis.can_trace() && analysis.graph().paths_complete();
    ui.strong(if complete {
        "Abstammungspfade"
    } else {
        "Abstammungspfade · vorläufig"
    });
    field(ui, "Kürzester Pfad", path_length(paths.shortest));
    field(ui, "Längster Pfad", path_length(paths.longest));
    field(ui, "Bekannte Pfade", paths.count.to_string());
    field(
        ui,
        "Erreichende Ausgangsknoten",
        paths.roots.len().to_string(),
    );
    if paths.roots.len() > 1 {
        ui.weak("Gemeinsamer Vorfahr mehrerer Ausgangsknoten");
    }
    ui.collapsing("Pfade je Ausgangs-Output", |ui| {
        for root in &paths.roots {
            let start = &analysis.graph().nodes()[root.node_index].output;
            ui.strong(format!(
                "Output #{} · Block {} · Position {}",
                start.id.index, start.block_height, start.id.transaction.position
            ));
            ui.add(egui::Label::new(RichText::new(hex::encode(start.txid)).monospace()).wrap());
            ui.label(format!(
                "{} Pfade · kürzester {} · längster {}",
                root.count,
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
    count.map_or_else(|| UNKNOWN.to_owned(), |count| count.to_string())
}

fn path_length(steps: usize) -> String {
    format!(
        "{steps} {}",
        if steps == 1 { "Schritt" } else { "Schritte" }
    )
}

fn format_age(seconds: i64) -> String {
    let elapsed = seconds.unsigned_abs();
    let days = elapsed / 86_400;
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
