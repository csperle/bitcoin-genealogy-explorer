use bitcoin_genealogy_explorer::esplora::{HttpRoute, LanApiEndpoint, TorSocksEndpoint};
use eframe::egui::{self, Align, Layout, RichText, TextEdit, TextStyle};

use crate::{
    data_provider::LAN_LABEL,
    preferences::{
        AppSettings, BlockExplorer, CUSTOM_ESPLORA_LABEL, ProviderPreset, ProviderSelection,
        ProviderSelectionError,
    },
};

use super::theme;

pub(super) const TITLE: &str = "Einstellungen";
pub(super) const APPLY: &str = "Übernehmen";
pub(super) const API_URL: &str = "API-Basis-URL";
pub(super) const BLOCK_EXPLORER: &str = "Blockchain-Explorer";
pub(super) const TIME_ZONE: &str = "Zeitzone";
pub(super) const NETWORK: &str = "Netzwerk";
const GENERAL: &str = "Allgemein";
const SOCKS_ADDRESS: &str = "SOCKS-Adresse";
const SOCKS_PORT: &str = "SOCKS-Port";
const INVALID_URL: &str =
    "Gib eine vollständige HTTP- oder HTTPS-URL ohne Zugangsdaten, Query oder Fragment ein.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Network,
    TorHelp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Off,
    Tor,
    Lan,
}

struct NetworkDraft {
    mode: Mode,
    socks_address: String,
    socks_port: String,
    lan_url: String,
}

impl NetworkDraft {
    fn new(route: Option<&HttpRoute>) -> Self {
        let mut draft = Self {
            mode: Mode::Off,
            socks_address: "127.0.0.1".to_owned(),
            socks_port: "9050".to_owned(),
            lan_url: String::new(),
        };
        match route {
            None => {}
            Some(HttpRoute::Tor(endpoint)) => {
                draft.mode = Mode::Tor;
                draft.socks_address = endpoint.socket_addr().ip().to_string();
                draft.socks_port = endpoint.socket_addr().port().to_string();
            }
            Some(HttpRoute::Lan(endpoint)) => {
                draft.mode = Mode::Lan;
                draft.lan_url = endpoint.as_str().to_owned();
            }
        }
        draft
    }

    fn route(&self) -> Result<Option<HttpRoute>, ProviderSelectionError> {
        match self.mode {
            Mode::Off => Ok(None),
            Mode::Tor => {
                let invalid = ProviderSelectionError::InvalidSocks;
                let address = self.socks_address.trim().parse().map_err(|_| invalid)?;
                let port = self.socks_port.trim().parse().map_err(|_| invalid)?;
                let endpoint = TorSocksEndpoint::new(address, port).map_err(|_| invalid)?;
                Ok(Some(HttpRoute::Tor(endpoint)))
            }
            Mode::Lan => LanApiEndpoint::parse(self.lan_url.trim())
                .map(|endpoint| Some(HttpRoute::Lan(endpoint)))
                .map_err(|_| ProviderSelectionError::InvalidLanApi),
        }
    }
}

pub(super) struct Dialog {
    draft: AppSettings,
    network: NetworkDraft,
    page: Page,
    presets: Vec<ProviderPreset>,
    default_online_provider: ProviderSelection,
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
        default_online_provider: ProviderSelection,
    ) -> Self {
        Self {
            network: NetworkDraft::new(draft.route.as_ref()),
            draft,
            page: Page::General,
            presets: presets.into_iter().collect(),
            default_online_provider,
            error: None,
        }
    }

    pub(super) fn show_network(&mut self) {
        self.page = Page::Network;
    }

    pub(super) fn set_error(&mut self, error: ProviderSelectionError) {
        self.page = match error {
            ProviderSelectionError::InvalidCustomUrl | ProviderSelectionError::InternalTorApi => {
                Page::General
            }
            ProviderSelectionError::InvalidSocks
            | ProviderSelectionError::InvalidLanApi
            | ProviderSelectionError::NetworkBusy => Page::Network,
            ProviderSelectionError::Unavailable => self.page,
        };
        self.error = Some(error);
    }

    pub(super) fn show(&mut self, ui: &egui::Ui, time_zone: &str, busy: bool) -> Action {
        let modal = egui::Modal::new(ui.scope_id().with("settings"))
            .frame(theme::panel(theme::SURFACE).inner_margin(egui::Margin::symmetric(16, 8)))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ui.ctx(), |contents| {
                contents.set_style(ui.style().clone());
                let viewport = ui.ctx().content_rect();
                contents.set_width((viewport.width() - 72.0).min(420.0));
                contents.spacing_mut().item_spacing.y = 4.0;
                contents.horizontal(|ui| {
                    ui.heading(RichText::new(TITLE).size(20.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(egui::Label::new(format!("{TIME_ZONE} · {time_zone}")).truncate())
                            .on_hover_text(time_zone);
                    });
                });
                contents.horizontal(|ui| {
                    if ui
                        .selectable_label(self.page == Page::General, GENERAL)
                        .clicked()
                    {
                        self.page = Page::General;
                    }
                    if ui
                        .selectable_label(self.page != Page::General, NETWORK)
                        .clicked()
                    {
                        self.page = Page::Network;
                    }
                });
                let panel =
                    theme::panel(theme::CANVAS).inner_margin(egui::Margin::symmetric(12, 8));
                let reserved_height = if self.error.is_some() { 190.0 } else { 146.0 };
                panel.show(contents, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt(match self.page {
                            Page::General => "general-settings",
                            Page::Network => "network-settings",
                            Page::TorHelp => "tor-help",
                        })
                        .max_height((viewport.height() - reserved_height).max(96.0))
                        .show(ui, |ui| match self.page {
                            Page::General => self.general(ui),
                            Page::Network => self.network(ui, busy),
                            Page::TorHelp => self.tor_help(ui),
                        });
                });

                if let Some(error) = self.error {
                    ui_error(contents, error);
                }
                contents.add_space(4.0);
                contents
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
                    .inner
            });
        let (apply, cancel) = modal.inner;
        if apply {
            match self.network.route() {
                Ok(route) => {
                    self.draft.route = route;
                    return Action::Apply(self.draft.clone());
                }
                Err(error) => {
                    self.set_error(error);
                    ui.ctx().request_repaint();
                }
            }
        }
        if cancel || modal.should_close() {
            Action::Cancel
        } else {
            Action::KeepOpen
        }
    }

    fn general(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Datenanbieter").strong());
        ui.weak("Die Auswahl gilt ab dem nächsten Analyselauf.");
        let lan_mode = self.network.mode == Mode::Lan;
        ui.spacing_mut().interact_size.y = 24.0;
        if lan_mode {
            let offline = self.presets.iter().any(|preset| {
                preset.offline
                    && self.draft.provider.selection == ProviderSelection::Preset(preset.id.clone())
            });
            if ui.radio(!offline, LAN_LABEL).clicked() {
                self.draft.provider.selection = self.default_online_provider.clone();
                self.error = None;
            }
        }
        for preset in self
            .presets
            .iter()
            .filter(|preset| !lan_mode || preset.offline)
        {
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
                    ui.add(egui::Label::new(RichText::new(endpoint).monospace().weak()).truncate());
                }
            });
        }
        if !lan_mode {
            let custom = ui.radio_value(
                &mut self.draft.provider.selection,
                ProviderSelection::CustomEsplora,
                CUSTOM_ESPLORA_LABEL,
            );
            if self.draft.provider.selection == ProviderSelection::CustomEsplora {
                let input = text_field(
                    ui,
                    API_URL,
                    &mut self.draft.provider.custom_esplora_url,
                    "https://esplora.example/api",
                );
                if custom.changed() {
                    input.request_focus();
                }
                if custom.changed() || input.changed() {
                    self.error = None;
                }
            }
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
    }

    fn network(&mut self, ui: &mut egui::Ui, busy: bool) {
        if busy {
            ui.weak(
                "Die Netzwerkroute kann nach Abschluss des laufenden Auftrags geändert werden.",
            );
        }
        ui.add_enabled_ui(!busy, |ui| {
            let old_mode = self.network.mode;
            ui.radio_value(&mut self.network.mode, Mode::Off, "Kein Online-Modus");
            ui.radio_value(
                &mut self.network.mode,
                Mode::Tor,
                "Externer Esplora-Anbieter über Tor",
            );
            ui.radio_value(&mut self.network.mode, Mode::Lan, "Esplora im LAN direkt");
            if self.network.mode != old_mode {
                self.error = None;
            }
            match self.network.mode {
                Mode::Off => {}
                Mode::Tor => {
                    ui.horizontal(|ui| {
                        let width = ui.available_width();
                        ui.vertical(|ui| {
                            ui.set_width(width - 89.0);
                            if text_field(ui, SOCKS_ADDRESS, &mut self.network.socks_address, "")
                                .changed()
                            {
                                self.error = None;
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_width(80.0);
                            if text_field(ui, SOCKS_PORT, &mut self.network.socks_port, "")
                                .changed()
                            {
                                self.error = None;
                            }
                        });
                    });
                }
                Mode::Lan => {
                    if text_field(
                        ui,
                        API_URL,
                        &mut self.network.lan_url,
                        "http://192.168.1.20:3000/api/",
                    )
                    .changed()
                    {
                        self.error = None;
                    }
                }
            }
        });
        if self.network.mode == Mode::Tor {
            ui.weak("Starte einen Tor-Dienst oder verwende einen vorhandenen Tor-Dienst im Netzwerk. Die App startet ihn nicht selbst.");
            if ui.button("Tor einrichten").clicked() {
                self.page = Page::TorHelp;
                ui.ctx().request_repaint();
            }
        }
    }

    fn tor_help(&mut self, ui: &mut egui::Ui) {
        if ui.button("Zurück zu Netzwerk").clicked() {
            self.page = Page::Network;
            ui.ctx().request_repaint();
        }
        ui.strong("Lokaler Dienst");
        ui.label("Installiere das Paket tor gemäss der Anleitung für deine Linux-Distribution, starte den Dienst und prüfe den SOCKS-Port. Die Vorgabe ist 127.0.0.1:9050.");
        ui.add(
            egui::Label::new("support.torproject.org/little-t-tor/getting-started/installing/")
                .selectable(true)
                .wrap(),
        );
        ui.strong("Tor Browser");
        ui.label("Lass den Tor Browser geöffnet und mit Tor verbunden. Lies unter «Einstellungen / Verbindung / Tor-Protokoll anzeigen» den TCP-SOCKS-Endpunkt ab, falls vorhanden. Ein Unix-Socket genügt nicht.");
        ui.strong("Dienst im LAN");
        ui.label("Erfrage IP und Port beim Betreiber. Verwende ein vertrauenswürdiges Netz oder VPN und gib den Port nur für berechtigte Rechner frei. SOCKS verschlüsselt den Weg zum Proxy nicht. Zieladressen und bei HTTP auch Inhalte können dort sichtbar sein.");
    }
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
            "Tor erfordert eine externe API. Wähle für eine private LAN-API den direkten LAN-Modus."
        }
        ProviderSelectionError::InvalidLanApi => {
            "Gib eine HTTP(S)-API-URL mit einer numerischen privaten IPv4- oder IPv6-ULA-Adresse ein."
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
