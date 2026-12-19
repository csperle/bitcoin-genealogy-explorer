use bitcoin_genealogy_explorer::esplora::{HttpRoute, TorSocksEndpoint};
use eframe::egui::{self, Align, Layout, RichText, TextEdit, TextStyle};

use crate::{
    data_provider::DataProvider,
    preferences::{
        AppSettings, BlockExplorer, CUSTOM_ESPLORA_LABEL, ProviderPreset, ProviderSelection,
        ProviderSelectionError,
    },
};

use super::{
    browser::{Link, LinkKind},
    theme,
};

pub(super) const TITLE: &str = "Einstellungen";
pub(super) const APPLY: &str = "Übernehmen";
pub(super) const API_URL: &str = "API-Basis-URL";
pub(super) const BLOCK_EXPLORER: &str = "Blockchain-Explorer";
pub(super) const TIME_ZONE: &str = "Zeitzone";
pub(super) const DIRECT_MODE: &str = "Direkte Verbindung";
pub(super) const TOR_MODE: &str = "Über Tor";
pub(super) const CHECK_TOR: &str = "Tor-Verbindung prüfen";
const SOCKS_ADDRESS: &str = "SOCKS-Adresse";
const SOCKS_PORT: &str = "SOCKS-Port";
const INVALID_URL: &str =
    "Gib eine vollständige HTTP- oder HTTPS-URL ohne Zugangsdaten, Query oder Fragment ein.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Direct,
    Tor,
    Offline,
}

pub(super) struct Dialog {
    draft: AppSettings,
    mode: Mode,
    online_provider: ProviderSelection,
    offline_provider: Option<ProviderSelection>,
    socks_address: String,
    socks_port: String,
    tor_help_open: bool,
    presets: Vec<ProviderPreset>,
    error: Option<ProviderSelectionError>,
}

pub(super) enum Action {
    KeepOpen,
    Cancel,
    Apply(AppSettings),
    CheckTor,
    OpenLink(Link),
}

impl Dialog {
    pub(super) fn new(
        draft: AppSettings,
        presets: impl IntoIterator<Item = ProviderPreset>,
        default_online_provider: ProviderSelection,
    ) -> Self {
        let presets: Vec<_> = presets.into_iter().collect();
        let mode = match draft.route {
            None => Mode::Offline,
            Some(HttpRoute::Tor(_)) => Mode::Tor,
            Some(HttpRoute::Direct | HttpRoute::Lan(_)) => Mode::Direct,
        };
        let online_provider = if mode == Mode::Offline {
            default_online_provider
        } else {
            draft.provider.selection.clone()
        };
        let offline_provider = if mode == Mode::Offline {
            Some(draft.provider.selection.clone())
        } else {
            presets
                .iter()
                .find(|preset| preset.offline)
                .map(|preset| ProviderSelection::Preset(preset.id.clone()))
        };
        let (socks_address, socks_port) = draft.last_tor_endpoint.map_or_else(
            || ("127.0.0.1".to_owned(), "9050".to_owned()),
            |endpoint| {
                let address = endpoint.socket_addr();
                (address.ip().to_string(), address.port().to_string())
            },
        );
        Self {
            draft,
            mode,
            online_provider,
            offline_provider,
            socks_address,
            socks_port,
            tor_help_open: false,
            presets,
            error: None,
        }
    }

    pub(super) fn set_error(&mut self, error: ProviderSelectionError) {
        self.error = Some(error);
    }

    fn submitted_settings(&self) -> Result<AppSettings, ProviderSelectionError> {
        let mut draft = self.draft.clone();
        draft.route = match self.mode {
            Mode::Direct => Some(HttpRoute::Direct),
            Mode::Tor => {
                let invalid = ProviderSelectionError::InvalidSocks;
                let address = self.socks_address.trim().parse().map_err(|_| invalid)?;
                let port = self.socks_port.trim().parse().map_err(|_| invalid)?;
                let endpoint = TorSocksEndpoint::new(address, port).map_err(|_| invalid)?;
                Some(HttpRoute::Tor(endpoint))
            }
            Mode::Offline => None,
        };
        draft.provider.selection = match self.mode {
            Mode::Offline => self
                .offline_provider
                .clone()
                .ok_or(ProviderSelectionError::Unavailable)?,
            Mode::Direct | Mode::Tor => self.online_provider.clone(),
        };
        Ok(draft)
    }

    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        time_zone: &str,
        busy: bool,
        can_check_tor: bool,
        applied: &AppSettings,
    ) -> Action {
        let modal = egui::Modal::new(ui.scope_id().with("settings"))
            .frame(theme::panel(theme::SURFACE).inner_margin(egui::Margin::symmetric(16, 12)))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ui.ctx(), |contents| {
                contents.set_style(ui.style().clone());
                if !ui.is_enabled() {
                    contents.disable();
                }
                let viewport = ui.ctx().content_rect();
                contents.set_width((viewport.width() - 64.0).min(460.0));
                contents.horizontal(|ui| {
                    ui.heading(RichText::new(TITLE).size(20.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(egui::Label::new(format!("{TIME_ZONE} · {time_zone}")).truncate())
                            .on_hover_text(time_zone);
                    });
                });
                let panel =
                    theme::panel(theme::CANVAS).inner_margin(egui::Margin::symmetric(12, 10));
                let reserved_height = if self.error.is_some() { 168.0 } else { 122.0 };
                let (check, link) = panel
                    .show(contents, |ui| {
                        ui.set_min_width(ui.available_width());
                        let top = ui.cursor().top();
                        self.api_modes(ui, busy);
                        let check = self.mode == Mode::Tor
                            && ui.add_enabled(
                                can_check_tor && self.matches_applied_network(applied),
                                egui::Button::new(CHECK_TOR),
                            )
                            .on_disabled_hover_text("Übernimm die Netzwerkeinstellungen und warte auf den Abschluss laufender Aufträge.")
                            .clicked();
                        let mode_height = ui.cursor().top() - top;
                        let scroll = &mut ui.spacing_mut().scroll;
                        scroll.floating = false;
                        scroll.bar_width = 6.0;
                        let link = egui::ScrollArea::vertical()
                            .id_salt("api-settings")
                            .max_height(
                                (viewport.height() - reserved_height - mode_height).max(80.0),
                            )
                            .show(ui, |ui| self.api_details(ui, busy))
                            .inner;
                        (check && self.matches_applied_network(applied), link)
                    })
                    .inner;

                if let Some(error) = self.error {
                    ui_error(contents, error);
                }
                let (apply, cancel) = contents
                    .allocate_ui_with_layout(
                        egui::vec2(
                            contents.available_width(),
                            contents.spacing().interact_size.y,
                        ),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            let apply = ui.add(theme::primary(APPLY)).clicked();
                            let cancel = ui.button("Abbrechen").clicked();
                            (apply, cancel)
                        },
                    )
                    .inner;
                (apply, cancel, check, link)
            });
        if !ui.is_enabled() {
            return Action::KeepOpen;
        }
        let (apply, cancel, check, _) = modal.inner;
        if apply {
            match self.submitted_settings() {
                Ok(draft) => return Action::Apply(draft),
                Err(error) => {
                    self.set_error(error);
                    ui.ctx().request_repaint();
                }
            }
        }
        if cancel || modal.should_close() {
            Action::Cancel
        } else if check {
            Action::CheckTor
        } else if let Some(link) = modal.inner.3 {
            Action::OpenLink(link)
        } else {
            Action::KeepOpen
        }
    }

    fn api_modes(&mut self, ui: &mut egui::Ui, busy: bool) {
        ui.strong("API-Abrufe");
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                let old_mode = self.mode;
                ui.radio_value(&mut self.mode, Mode::Direct, DIRECT_MODE);
                ui.radio_value(&mut self.mode, Mode::Tor, TOR_MODE);
                ui.add_enabled_ui(self.offline_provider.is_some(), |ui| {
                    ui.radio_value(&mut self.mode, Mode::Offline, DataProvider::OFFLINE_LABEL);
                });
                if self.mode != old_mode {
                    self.error = None;
                }
            });
        });
    }

    fn api_details(&mut self, ui: &mut egui::Ui, busy: bool) -> Option<Link> {
        ui.spacing_mut().item_spacing.y = 3.0;
        if busy {
            ui.weak(
                "Die Netzwerkroute kann nach Abschluss des laufenden Auftrags geändert werden.",
            );
        }
        ui.weak(match self.mode {
            Mode::Direct => "Esplora im LAN oder Internet direkt abrufen.",
            Mode::Tor => "Eine externe Esplora-API über einen Tor-Dienst abrufen.",
            Mode::Offline => "Die Beispieladresse mit lokalen Daten untersuchen.",
        });

        if self.mode != Mode::Offline {
            ui.add_space(3.0);
            self.online_provider(ui);
        }
        let link = if self.mode == Mode::Tor {
            self.tor_settings(ui, busy)
        } else {
            None
        };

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
        link
    }

    fn matches_applied_network(&self, applied: &AppSettings) -> bool {
        self.submitted_settings().is_ok_and(|mut draft| {
            draft.normalize_provider(applied).is_ok()
                && draft.route == applied.route
                && draft.provider == applied.provider
        })
    }

    fn online_provider(&mut self, ui: &mut egui::Ui) {
        ui.strong("Datenanbieter");
        ui.horizontal_wrapped(|ui| {
            for preset in self.presets.iter().filter(|preset| !preset.offline) {
                if ui
                    .radio_value(
                        &mut self.online_provider,
                        ProviderSelection::Preset(preset.id.clone()),
                        &preset.label,
                    )
                    .changed()
                {
                    self.error = None;
                }
            }
            if ui
                .radio_value(
                    &mut self.online_provider,
                    ProviderSelection::CustomEsplora,
                    CUSTOM_ESPLORA_LABEL,
                )
                .changed()
            {
                self.error = None;
            }
        });
        if self.online_provider == ProviderSelection::CustomEsplora {
            let hint = match self.mode {
                Mode::Direct => "https://esplora.example/api oder http://192.168.1.20/api",
                _ => "https://esplora.example/api",
            };
            if text_field(
                ui,
                API_URL,
                &mut self.draft.provider.custom_esplora_url,
                hint,
            )
            .changed()
            {
                self.error = None;
            }
        } else if let Some(endpoint) = self
            .presets
            .iter()
            .find(|preset| self.online_provider == ProviderSelection::Preset(preset.id.clone()))
            .and_then(|preset| preset.endpoint.as_deref())
        {
            ui.add(egui::Label::new(RichText::new(endpoint).monospace().weak()).truncate());
        }
    }

    fn tor_settings(&mut self, ui: &mut egui::Ui, busy: bool) -> Option<Link> {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.strong("Tor-Dienst");
            if ui
                .add(egui::Button::new("Tor einrichten").selected(self.tor_help_open))
                .clicked()
            {
                self.tor_help_open = !self.tor_help_open;
            }
        });
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                let width = ui.available_width() - ui.spacing().item_spacing.x;
                ui.vertical(|ui| {
                    ui.set_width(width - 90.0);
                    if text_field(ui, SOCKS_ADDRESS, &mut self.socks_address, "").changed() {
                        self.error = None;
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width(90.0);
                    if text_field(ui, SOCKS_PORT, &mut self.socks_port, "").changed() {
                        self.error = None;
                    }
                });
            });
        });
        if self.tor_help_open {
            ui.indent("tor-help", tor_help).inner
        } else {
            None
        }
    }
}

fn tor_help(ui: &mut egui::Ui) -> Option<Link> {
    ui.weak("Die App verwendet einen separat gestarteten Tor-Dienst.");
    ui.strong("Lokaler Dienst");
    ui.label("Installiere das Paket tor gemäss der Anleitung für deine Linux-Distribution, starte den Dienst und prüfe den SOCKS-Port. Die Vorgabe ist 127.0.0.1:9050.");
    let link = Link::show(
        ui,
        "Installationsanleitung des Tor Projects",
        "https://support.torproject.org/little-t-tor/getting-started/installing/",
        LinkKind::TorInstallation,
    );
    ui.strong("Tor Browser");
    ui.label("Lass den Tor Browser geöffnet und mit Tor verbunden. Lies unter «Einstellungen / Verbindung / Tor-Protokoll anzeigen» den TCP-SOCKS-Endpunkt ab, falls vorhanden. Ein Unix-Socket genügt nicht.");
    ui.strong("Dienst im LAN");
    ui.label("Erfrage IP und Port beim Betreiber. Verwende ein vertrauenswürdiges Netz oder VPN und gib den Port nur für berechtigte Rechner frei. SOCKS verschlüsselt den Weg zum Proxy nicht. Zieladressen und bei HTTP auch Inhalte können dort sichtbar sein.");
    link
}

fn text_field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str) -> egui::Response {
    let label = ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .font(TextStyle::Monospace)
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    )
    .labelled_by(label.id)
}

fn ui_error(ui: &mut egui::Ui, error: ProviderSelectionError) {
    let message = match error {
        ProviderSelectionError::InvalidCustomUrl => INVALID_URL,
        ProviderSelectionError::InternalTorApi => {
            "Tor erfordert eine externe API. Wähle für eine private LAN-API «Direkte Verbindung»."
        }
        ProviderSelectionError::InvalidSocks => {
            "Gib eine numerische Loopback- oder private LAN-IP und einen SOCKS-Port von 1 bis 65535 ein."
        }
        ProviderSelectionError::NetworkBusy => "Warte auf den Abschluss des laufenden Auftrags.",
        ProviderSelectionError::Unavailable => {
            "Der Datenanbieter konnte nicht eingerichtet werden."
        }
    };
    ui.colored_label(theme::ERROR, message);
}
