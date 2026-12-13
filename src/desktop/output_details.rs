use bitcoin_genealogy_explorer::{Inspection, Node, OpenReason};
use eframe::egui::{self, RichText};

use super::theme;

pub(super) fn show(ui: &mut egui::Ui, selected: Option<(&Node, &str)>) {
    ui.label(RichText::new("Output-Details").size(17.0).strong());
    ui.separator();
    if let Some((node, label)) = selected {
        egui::ScrollArea::vertical()
            .id_salt(node.output.id)
            .auto_shrink([false, false])
            .show(ui, |ui| show_details(ui, node, label));
    } else {
        ui.weak("Wähle einen Output im Graphen aus.");
    }
}

fn show_details(ui: &mut egui::Ui, node: &Node, label: &str) {
    let output = &node.output;
    ui.label(RichText::new(label).size(19.0).strong());
    ui.weak(format!(
        "Output #{}  ·  Layer {}",
        output.id.index, node.layer
    ));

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

    ui.add_space(4.0);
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
