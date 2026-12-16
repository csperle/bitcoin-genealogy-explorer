use std::{io::ErrorKind, sync::Arc};

use eframe::egui::{self, Align, Layout, RichText, TextEdit, TextStyle};

use super::{BlockExplorer, DataProvider, theme};

pub(super) const TITLE: &str = "Einstellungen";
pub(super) const APPLY: &str = "Übernehmen";
pub(super) const API_URL: &str = "API-Basis-URL";
pub(super) const BLOCK_EXPLORER: &str = "Blockchain-Explorer";
const INVALID_URL: &str =
    "Gib eine vollständige HTTP- oder HTTPS-URL ohne Zugangsdaten, Query oder Fragment ein.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Preset(usize),
    Custom,
}

pub(super) struct Dialog {
    choice: Choice,
    endpoint: String,
    explorer: BlockExplorer,
    error: Option<&'static str>,
}

pub(super) enum Action {
    KeepOpen,
    Cancel,
    ApplyPreset(usize, BlockExplorer),
    ApplyCustom(DataProvider, BlockExplorer),
}

impl Dialog {
    pub(super) fn new(
        preset: Option<usize>,
        endpoint: Option<&str>,
        explorer: BlockExplorer,
    ) -> Self {
        Self {
            choice: preset.map_or(Choice::Custom, Choice::Preset),
            endpoint: endpoint.unwrap_or_default().to_owned(),
            explorer,
            error: None,
        }
    }

    pub(super) fn show(&mut self, ui: &egui::Ui, providers: &[Arc<DataProvider>]) -> Action {
        let modal = egui::Modal::new(ui.scope_id().with("settings"))
            .frame(theme::panel(theme::SURFACE).inner_margin(16))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ui.ctx(), |contents| {
                contents.set_style(ui.style().clone());
                contents.set_width((ui.ctx().content_rect().width() - 72.0).min(396.0));
                contents.spacing_mut().item_spacing.y = 4.0;
                contents.heading(RichText::new(TITLE).size(20.0).strong());
                contents.add_space(6.0);

                theme::panel(theme::CANVAS).show(contents, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("Datenanbieter").strong());
                    ui.weak("Die Auswahl gilt ab dem nächsten Analyselauf.");
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(98.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().interact_size.y = 24.0;
                            for (index, provider) in providers.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let choice = Choice::Preset(index);
                                    ui.radio_value(&mut self.choice, choice, provider.label());
                                    if self.choice == choice
                                        && let Some(endpoint) = provider.online_endpoint()
                                    {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(endpoint).monospace().weak(),
                                            )
                                            .truncate(),
                                        );
                                    }
                                });
                            }
                        });
                    let custom = ui.radio_value(
                        &mut self.choice,
                        Choice::Custom,
                        DataProvider::CUSTOM_LABEL,
                    );
                    if self.choice == Choice::Custom {
                        let label = ui.label(API_URL);
                        let input = ui
                            .add(
                                TextEdit::singleline(&mut self.endpoint)
                                    .font(TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(DataProvider::CUSTOM_URL_HINT),
                            )
                            .labelled_by(label.id);
                        if custom.changed() {
                            input.request_focus();
                        }
                        if input.changed() {
                            self.error = None;
                        }
                        if let Some(error) = self.error {
                            ui.colored_label(theme::ERROR, error);
                        }
                    } else {
                        self.error = None;
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let label = ui.label(RichText::new(BLOCK_EXPLORER).strong());
                        egui::ComboBox::from_id_salt("block_explorer")
                            .selected_text(self.explorer.label())
                            .show_ui(ui, |ui| {
                                for explorer in BlockExplorer::OPTIONS {
                                    ui.selectable_value(
                                        &mut self.explorer,
                                        explorer,
                                        explorer.label(),
                                    );
                                }
                            })
                            .response
                            .labelled_by(label.id);
                    });
                });

                contents.add_space(8.0);
                contents
                    .with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let apply = ui.add(theme::primary(APPLY)).clicked();
                        let cancel = ui.button("Abbrechen").clicked();
                        (apply, cancel)
                    })
                    .inner
            });
        let (apply, cancel) = modal.inner;
        if apply {
            match self.choice {
                Choice::Preset(index) => Action::ApplyPreset(index, self.explorer),
                Choice::Custom => match DataProvider::custom_esplora(&self.endpoint) {
                    Ok(provider) => Action::ApplyCustom(provider, self.explorer),
                    Err(error) => {
                        self.error = Some(if error.kind() == ErrorKind::InvalidInput {
                            INVALID_URL
                        } else {
                            "Der Esplora-Anbieter konnte nicht eingerichtet werden."
                        });
                        ui.ctx().request_repaint();
                        Action::KeepOpen
                    }
                },
            }
        } else if cancel || modal.should_close() {
            Action::Cancel
        } else {
            Action::KeepOpen
        }
    }
}
