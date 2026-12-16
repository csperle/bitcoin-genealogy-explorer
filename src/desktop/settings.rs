use eframe::egui::{self, Align, Layout, RichText, TextEdit, TextStyle};

use crate::preferences::{
    AppSettings, BlockExplorer, CUSTOM_ESPLORA_LABEL, ProviderPreset, ProviderSelection,
    ProviderSelectionError,
};

use super::theme;

pub(super) const TITLE: &str = "Einstellungen";
pub(super) const APPLY: &str = "Übernehmen";
pub(super) const API_URL: &str = "API-Basis-URL";
pub(super) const BLOCK_EXPLORER: &str = "Blockchain-Explorer";
pub(super) const TIME_ZONE: &str = "Zeitzone";
const INVALID_URL: &str =
    "Gib eine vollständige HTTP- oder HTTPS-URL ohne Zugangsdaten, Query oder Fragment ein.";

const CUSTOM_URL_HINT: &str = "https://esplora.example/api";

pub(super) struct Dialog {
    draft: AppSettings,
    presets: Vec<ProviderPreset>,
    error: Option<ProviderSelectionError>,
}

pub(super) enum Action {
    KeepOpen,
    Cancel,
    Apply(AppSettings),
}

impl Dialog {
    pub(super) fn new(
        draft: AppSettings,
        presets: impl IntoIterator<Item = ProviderPreset>,
    ) -> Self {
        Self {
            draft,
            presets: presets.into_iter().collect(),
            error: None,
        }
    }

    pub(super) fn set_error(&mut self, error: ProviderSelectionError) {
        self.error = Some(error);
    }

    pub(super) fn show(&mut self, ui: &egui::Ui, time_zone: &str) -> Action {
        let modal = egui::Modal::new(ui.scope_id().with("settings"))
            .frame(theme::panel(theme::SURFACE).inner_margin(egui::Margin::symmetric(16, 8)))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ui.ctx(), |contents| {
                contents.set_style(ui.style().clone());
                contents.set_width((ui.ctx().content_rect().width() - 72.0).min(396.0));
                contents.spacing_mut().item_spacing.y = 4.0;
                contents.horizontal(|ui| {
                    ui.heading(RichText::new(TITLE).size(20.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(egui::Label::new(format!("{TIME_ZONE} · {time_zone}")).truncate())
                            .on_hover_text(time_zone);
                    });
                });
                contents.add_space(4.0);

                let panel =
                    theme::panel(theme::CANVAS).inner_margin(egui::Margin::symmetric(12, 8));
                panel.show(contents, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("Datenanbieter").strong());
                    ui.weak("Die Auswahl gilt ab dem nächsten Analyselauf.");
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(98.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().interact_size.y = 24.0;
                            for preset in &self.presets {
                                ui.horizontal(|ui| {
                                    let choice = ProviderSelection::Preset(preset.id.clone());
                                    if ui
                                        .radio_value(
                                            &mut self.draft.provider.selection,
                                            choice.clone(),
                                            &preset.label,
                                        )
                                        .changed()
                                    {
                                        self.error = None;
                                    }
                                    if self.draft.provider.selection == choice
                                        && let Some(endpoint) = &preset.endpoint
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
                        &mut self.draft.provider.selection,
                        ProviderSelection::CustomEsplora,
                        CUSTOM_ESPLORA_LABEL,
                    );
                    if self.draft.provider.selection == ProviderSelection::CustomEsplora {
                        let label = ui.label(API_URL);
                        let input = ui
                            .add(
                                TextEdit::singleline(&mut self.draft.provider.custom_esplora_url)
                                    .font(TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(CUSTOM_URL_HINT),
                            )
                            .labelled_by(label.id);
                        if custom.changed() {
                            input.request_focus();
                        }
                        if custom.changed() || input.changed() {
                            self.error = None;
                        }
                    }
                    if let Some(error) = self.error {
                        let message = match error {
                            ProviderSelectionError::InvalidCustomUrl => INVALID_URL,
                            ProviderSelectionError::Unavailable => {
                                "Der Datenanbieter konnte nicht eingerichtet werden."
                            }
                        };
                        ui.colored_label(theme::ERROR, message);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let label = ui.label(RichText::new(BLOCK_EXPLORER).strong());
                        egui::ComboBox::from_id_salt("block_explorer")
                            .selected_text(self.draft.block_explorer.label())
                            .show_ui(ui, |ui| {
                                for explorer in BlockExplorer::OPTIONS {
                                    ui.selectable_value(
                                        &mut self.draft.block_explorer,
                                        explorer,
                                        explorer.label(),
                                    );
                                }
                            })
                            .response
                            .labelled_by(label.id);
                    });
                });

                contents.add_space(4.0);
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
            Action::Apply(self.draft.clone())
        } else if cancel || modal.should_close() {
            Action::Cancel
        } else {
            Action::KeepOpen
        }
    }
}
