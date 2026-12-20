mod pattern_info;

use bitcoin::AddressType;
use bitcoin_genealogy_explorer::{
    Analysis, Inspection, Node, OpenReason, PathStatistics, SpendStatus,
};
use eframe::egui::{self, RichText};

use super::{
    DisplayOptions,
    browser::{Link, LinkKind},
    graph_layout::EdgeCounts,
    output_format::{self, UNKNOWN, number, quantity},
    theme::{self, detail_section},
};

pub(super) fn show(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    selected: Option<(&Node, EdgeCounts)>,
    paths: Option<&PathStatistics>,
    dismissible: bool,
    display: DisplayOptions<'_>,
) -> (bool, Option<Link>) {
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
    let link = if let Some((node, edges)) = selected {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::vertical()
            .id_salt(node.output.id)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                show_details(ui, analysis, node, edges, paths, display)
            })
            .inner
    } else {
        ui.weak("Wähle einen Output im Graphen aus.");
        None
    };
    (closed, link)
}

fn show_details(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    node: &Node,
    edges: EdgeCounts,
    paths: Option<&PathStatistics>,
    display: DisplayOptions<'_>,
) -> Option<Link> {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.spacing_mut().interact_size.y = 24.0;
    show_summary(ui, node, paths.is_some_and(|paths| paths.roots.len() > 1));
    detail_section(ui, "Output-Eigenschaften", true, |ui| {
        show_output(ui, analysis, node)
    });
    let link = detail_section(ui, "Transaktion und Block", false, |ui| {
        show_transaction(ui, analysis, node, display)
    })
    .flatten();
    if let Some(pattern) = node.output.metadata.transaction_pattern.as_deref()
        && let Some(kind) = pattern.visible_kind()
    {
        detail_section(ui, "Transaktionsmuster", true, |ui| {
            pattern_info::show(ui, pattern, kind)
        });
    }
    detail_section(ui, "Untersuchungsstatus", true, |ui| {
        show_inspection(ui, node, edges)
    });
    detail_section(ui, "Abstammungspfade", true, |ui| {
        if let Some(paths) = paths {
            show_paths(ui, analysis, paths);
        }
    });
    detail_section(ui, "Technische Details", false, |ui| {
        show_technical_details(ui, node)
    });
    link
}

fn show_summary(ui: &mut egui::Ui, node: &Node, shared: bool) {
    let output = &node.output;
    let index = number(output.id.index);
    let total = output
        .metadata
        .output_count
        .map(|count| format!(" von {}", number(count)))
        .unwrap_or_default();
    theme::panel(theme::BACKGROUND)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.weak(format!(
                "Output #{index}{total}  ·  Layer {}",
                number(node.layer)
            ));
            ui.label(
                RichText::new(output_format::short_identity(output))
                    .monospace()
                    .size(16.0)
                    .strong(),
            );
            if let Some(address) = output.metadata.address() {
                let kind = match address.address_type() {
                    Some(AddressType::P2pkh) => "Legacy (P2PKH)",
                    Some(AddressType::P2sh) => "P2SH",
                    Some(AddressType::P2wpkh) => "Native SegWit (P2WPKH)",
                    Some(AddressType::P2wsh) => "Native SegWit (P2WSH)",
                    Some(AddressType::P2tr) => "Taproot (P2TR)",
                    Some(AddressType::P2a) => "Pay-to-Anchor (P2A)",
                    _ => "Unbekannter Typ",
                };
                ui.weak(kind);
            }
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
        if node.is_root {
            output_format::spend_status_label(node.spend_status)
        } else if node.spend_status == SpendStatus::Spent {
            "Ausgabe belegt"
        } else {
            "Ausgabestatus unbekannt"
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

fn show_transaction(
    ui: &mut egui::Ui,
    analysis: &Analysis,
    node: &Node,
    display: DisplayOptions<'_>,
) -> Option<Link> {
    let output = &node.output;
    let metadata = &output.metadata;
    copyable(ui, "Transaktions-ID", hex::encode(output.txid));
    let link = if let Some(explorer) = display.explorer {
        let links = explorer.output_links(output);
        let transaction = links.transaction.and_then(|url| {
            Link::show(
                ui,
                format!("Transaktion in {} öffnen", explorer.label()),
                url,
                LinkKind::Transaction,
            )
        });
        let block = Link::show(
            ui,
            format!("Block in {} öffnen", explorer.label()),
            links.block,
            LinkKind::Block,
        );
        transaction.or(block)
    } else {
        ui.weak("Für Beispieldaten ist kein Explorer-Link verfügbar.");
        None
    };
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
        metadata
            .block_time
            .map(|seconds| {
                let (date, time) = display.time_zone.date_and_time(seconds);
                format!("{date} · {time}")
            })
            .unwrap_or_else(|| UNKNOWN.to_owned()),
    );
    field(
        ui,
        "Alter bei Analysestart",
        block_time.map_or_else(
            || UNKNOWN.to_owned(),
            |time| output_format::age_at(time, analysis.started_at().into()),
        ),
    );
    link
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
    field(
        ui,
        "Anliegende Graphkanten gesamt",
        number(edges.to_predecessors + edges.from_spenders),
    );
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
                    OpenReason::Pending => "noch offen",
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
