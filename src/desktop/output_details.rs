use bitcoin_genealogy_explorer::{Inspection, Node, OpenReason};
use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, selected: Option<(&Node, &str)>) {
    ui.heading("Output-Details");
    if let Some((node, label)) = selected {
        egui::ScrollArea::vertical().show(ui, |ui| show_details(ui, node, label));
    } else {
        ui.label("Wähle einen Output im Graphen aus.");
    }
}

fn show_details(ui: &mut egui::Ui, node: &Node, label: &str) {
    let output = &node.output;
    ui.label(format!(
        "{} · Output-Index {} · Layer {}",
        label, output.id.index, node.layer
    ));
    ui.horizontal_wrapped(|ui| {
        ui.label("Transaktions-ID");
        ui.monospace(hex::encode(output.txid));
    });
    if let Some(inputs) = node.inputs() {
        let resolved = inputs
            .iter()
            .filter(|input| input.predecessor.is_ok())
            .count();
        ui.label(format!(
            "{} Inputs · {resolved} Abstammungskanten",
            inputs.len()
        ));
        for (index, input) in inputs.iter().enumerate() {
            if let Err(reason) = input.predecessor {
                let reason = match reason {
                    OpenReason::Unavailable => "nicht abrufbar",
                    OpenReason::Ambiguous => "mehrdeutig",
                    OpenReason::Inconsistent => "widersprüchlich",
                };
                ui.label(format!(
                    "Input {index} · {reason} · {}:{}",
                    hex::encode(input.previous.txid),
                    input.previous.index
                ));
            }
        }
    } else {
        ui.label(match node.inspection {
            Inspection::Pending => "Noch nicht untersucht",
            Inspection::Coinbase => "Coinbase-Endpunkt",
            Inspection::Unavailable => "Transaktionsdaten nicht abrufbar",
            Inspection::Inconsistent => "Widersprüchliche Transaktionsdaten",
            Inspection::Inputs(_) => unreachable!(),
        });
    }
    ui.label(format!(
        "Block {} · Transaktionsposition {}",
        output.block_height, output.id.transaction.position
    ));
    ui.horizontal_wrapped(|ui| {
        ui.label("Block-Hash");
        ui.monospace(hex::encode(output.id.transaction.block_hash));
    });
}
