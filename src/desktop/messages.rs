use bitcoin_genealogy_explorer::{HistoryError, HistoryIssue, HistoryStatus, MainnetAddressError};
use eframe::egui::{self, Align, Color32, Layout, RichText};

use crate::preferences::ProviderSelectionError;

use super::{run_types::FailedStep, theme};

pub(super) const RESTART_WARNING: &str =
    "Die Ergebnisse der aktuellen Analyse gehen beim Neustart verloren.";
pub(super) const RESTART_ACTION: &str = "Verwerfen und neu starten";
pub(super) const PRIVACY_TITLE: &str = "Datenschutz bei der Online-Analyse";
pub(super) const PRIVACY_ACTION: &str = "Online-Analyse starten";
pub(super) const BROWSER_TITLE: &str = "Externen Link öffnen";
pub(super) const BROWSER_ACTION: &str = "Im Browser öffnen";

pub(super) const SOCKS_FAILED: &str = "Verbindungsaufbau über SOCKS fehlgeschlagen";
pub(super) const SOCKS_UNKNOWN: &str = "SOCKS-Zustand nicht bestimmbar";
pub(super) const TOR_CHECK_FAILED: &str = "Tor-Prüfung fehlgeschlagen";
pub(super) const TOR_EXIT_NOT_RECOGNIZED: &str = "Tor-Ausgang nicht erkannt";
pub(super) const SOURCE_UNAVAILABLE: &str = "Datenquelle nicht verfügbar";
pub(super) const ANALYSIS_CANCELLED: &str = "Analyse abgebrochen";
pub(super) const TOR_BLOCKED: &str = "Online-Analyse für diesen SOCKS-Endpunkt gesperrt";

#[derive(Clone, Copy)]
pub(super) enum Severity {
    Warning,
    Alert,
}

impl Severity {
    pub(super) const fn color(self) -> Color32 {
        match self {
            Self::Warning => theme::ACCENT,
            Self::Alert => theme::ERROR,
        }
    }

    pub(super) fn show(self, ui: &mut egui::Ui, message: impl Into<String>) {
        ui.label(RichText::new(message).color(self.color()));
    }
}

#[derive(Clone, Copy)]
pub(super) enum Decision {
    Cancel,
    Confirm { open_in_background: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Proceed,
    OpenBrowser,
}

pub(super) fn restart(ui: &egui::Ui, previous: &str, next: &str) -> Option<Decision> {
    confirm(
        ui,
        "restart_notice",
        "Neue Analyse starten?",
        RESTART_ACTION,
        ActionKind::Proceed,
        RESTART_WARNING,
        |ui| {
            context(ui, |ui| {
                if previous == next {
                    ui.weak("Bitcoin-Adresse");
                    value(ui, next);
                } else {
                    ui.weak("Bisherige Adresse");
                    value(ui, previous);
                    ui.weak("Neue Adresse");
                    value(ui, next);
                }
            });
        },
    )
}

pub(super) fn online_privacy(
    ui: &egui::Ui,
    provider: &str,
    endpoint: &str,
    via_tor: bool,
) -> Option<Decision> {
    confirm(
        ui,
        "privacy_notice",
        PRIVACY_TITLE,
        PRIVACY_ACTION,
        ActionKind::Proceed,
        if via_tor {
            "Der Anbieter kann die über Tor abgefragten Bitcoin-Adressen und Transaktions-IDs sehen."
        } else {
            "Bei einer direkten Verbindung kann der Anbieter deine IP-Adresse, die abgefragten Bitcoin-Adressen und Transaktions-IDs sehen."
        },
        |ui| {
            context(ui, |ui| {
                ui.weak("Datenanbieter");
                ui.horizontal_wrapped(|ui| {
                    ui.strong(provider);
                    ui.label(if via_tor {
                        "Über Tor"
                    } else {
                        "Direkte Verbindung"
                    });
                });
                let scroll = &mut ui.spacing_mut().scroll;
                scroll.floating = false;
                scroll.bar_width = 6.0;
                egui::ScrollArea::vertical()
                    .id_salt(endpoint)
                    .min_scrolled_height(0.0)
                    .max_height(46.0)
                    .show(ui, |ui| value(ui, endpoint));
            });
            ui.label("Die Freigabe gilt für diesen Endpunkt und diese Verbindungsart bis zum Ende der Sitzung.");
        },
    )
}

pub(super) fn external_link(ui: &egui::Ui, url: &str, is_transaction: bool) -> Option<Decision> {
    confirm(
        ui,
        "external_browser",
        BROWSER_TITLE,
        BROWSER_ACTION,
        ActionKind::OpenBrowser,
        "Für den Aufruf gelten die Netzwerkeinstellungen deines Browsers. Die Website kann die IP-Adresse deines Browsers erfahren.",
        |ui| {
            ui.label(if is_transaction {
                "Der Link übermittelt die angezeigte Transaktions-ID an den Explorer."
            } else {
                "Der Link übermittelt den angezeigten Block-Hash an den Explorer."
            });
            context(ui, |ui| {
                ui.weak("Zieladresse");
                value(ui, url);
            });
        },
    )
}

fn confirm(
    ui: &egui::Ui,
    id: &'static str,
    title: &str,
    action: &str,
    action_kind: ActionKind,
    summary: &str,
    body: impl FnOnce(&mut egui::Ui),
) -> Option<Decision> {
    let viewport = ui.ctx().content_rect();
    let modal = egui::Modal::new(ui.scope_id().with(id))
        .frame(
            theme::panel(theme::SURFACE)
                .inner_margin(18)
                .corner_radius(12)
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(128),
                }),
        )
        .backdrop_color(Color32::from_black_alpha(150));
    // Reopening a modal reuses its egui area. Bring it above the current workspace dialog.
    ui.ctx().move_to_top(modal.area.layer());
    let modal = modal.show(ui.ctx(), |contents| {
        contents.set_style(ui.style().clone());
        contents.set_width((viewport.width() - 56.0).min(418.0));
        Severity::Warning.show(contents, "Warnung");
        contents.heading(RichText::new(title).size(20.0).strong());
        contents.label(summary);
        let body_height = viewport.height() - contents.min_size().y - 100.0;
        egui::ScrollArea::vertical()
            .max_height(body_height.max(60.0))
            .show(contents, body);
        contents.separator();
        contents
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().interact_size.y = 32.0;
                let confirm = ui.add(theme::primary(action));
                let cancel = ui.button("Abbrechen");
                (confirm, cancel)
            })
            .inner
    });
    if !modal.is_top_modal {
        ui.ctx().request_repaint();
        return None;
    }
    let (confirm, cancel) = &modal.inner;
    let open_in_background =
        action_kind == ActionKind::OpenBrowser && confirm.clicked_with_open_in_background();
    if cancel.clicked() || modal.should_close() {
        Some(Decision::Cancel)
    } else if confirm.clicked() || open_in_background {
        Some(Decision::Confirm { open_in_background })
    } else {
        None
    }
}

fn context(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    theme::panel(theme::CANVAS).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
}

fn value(ui: &mut egui::Ui, value: &str) {
    let mut text = egui::text::LayoutJob::simple(
        value.to_owned(),
        egui::TextStyle::Monospace.resolve(ui.style()),
        theme::TEXT,
        ui.available_width(),
    );
    text.wrap.break_anywhere = true;
    ui.add(egui::Label::new(text).selectable(true));
}

pub(super) fn address_error(ui: &mut egui::Ui, error: MainnetAddressError) {
    Severity::Alert.show(
        ui,
        match error {
            MainnetAddressError::InvalidAddress => "Ungültige Bitcoin-Adresse.",
            MainnetAddressError::WrongNetwork => "Die Adresse gehört nicht zum Bitcoin Mainnet.",
        },
    );
}

pub(super) fn settings_error(ui: &mut egui::Ui, error: ProviderSelectionError) {
    Severity::Alert.show(
        ui,
        match error {
            ProviderSelectionError::InvalidCustomUrl => {
                "Gib Host:Port oder eine HTTP(S)-URL ohne Zugangsdaten, Query oder Fragment ein."
            }
            ProviderSelectionError::InternalTorApi => {
                "Tor erfordert eine externe API. Wähle für eine private LAN-API «Direkte Verbindung»."
            }
            ProviderSelectionError::InvalidSocks => {
                "Gib eine numerische Loopback- oder private LAN-IP und einen SOCKS-Port von 1 bis 65535 ein."
            }
            ProviderSelectionError::NetworkBusy => "Warte auf den Abschluss des laufenden Auftrags.",
            ProviderSelectionError::Unavailable => "Der Datenanbieter konnte nicht eingerichtet werden.",
        },
    );
}

pub(super) fn proxy_failure(
    ui: &mut egui::Ui,
    step: &FailedStep,
    endpoint: std::net::SocketAddr,
) -> bool {
    let step = match step {
        FailedStep::Cutoff => "Stichtagsermittlung".to_owned(),
        FailedStep::History => "Historienabruf".to_owned(),
        FailedStep::Layer(layer) => format!("Layer {layer}"),
        FailedStep::Node(layer) => format!("Knoten in Layer {layer}"),
    };
    let hint = if endpoint.ip().is_loopback() {
        "Prüfe, ob der Tor-Dienst läuft."
    } else {
        "Prüfe, ob der Tor-Dienst läuft, im LAN erreichbar ist und den Zugriff erlaubt."
    };
    ui.horizontal_wrapped(|ui| {
        Severity::Alert.show(
            ui,
            format!("{step} · SOCKS-Endpunkt {endpoint} ist nicht erreichbar. {hint}"),
        );
        ui.button("Einstellungen öffnen").clicked()
    })
    .inner
}

pub(super) fn history_unavailable(ui: &mut egui::Ui) {
    Severity::Alert.show(ui, "Die Historienabfrage ist nicht verfügbar.");
}

pub(super) fn layer_unavailable(ui: &mut egui::Ui) {
    Severity::Alert.show(
        ui,
        "Die Layer-Untersuchung ist nicht verfügbar. Starte eine neue Analyse, um es erneut zu versuchen.",
    );
}

pub(super) fn trace_blocked(ui: &mut egui::Ui) {
    Severity::Warning.show(ui, "Vorläufiger Layer 0 · Rückverfolgung gesperrt.");
}

pub(super) fn route_changed(ui: &mut egui::Ui) {
    Severity::Warning.show(
        ui,
        "Netzwerkroute geändert. Starte eine neue Analyse für weitere Abrufe.",
    );
}

pub(super) fn cutoff_error(ui: &mut egui::Ui, error: HistoryError) {
    let (HistoryError::Unverifiable(issue) | HistoryError::Interrupted(issue)) = error;
    if issue == HistoryIssue::Cancelled {
        ui.weak("Ermittlung des Stichtags abgebrochen.");
    } else {
        Severity::Alert.show(
            ui,
            format!(
                "Stichtag konnte nicht ermittelt werden. {}",
                history_issue(issue)
            ),
        );
    }
}

pub(super) fn status_of_history(ui: &mut egui::Ui, status: HistoryStatus) {
    match status {
        HistoryStatus::CompleteAccordingToSource => {
            ui.weak("Historie vollständig gemäss Datenquelle.");
        }
        HistoryStatus::Unverifiable(issue) => Severity::Warning.show(
            ui,
            format!(
                "Vollständigkeit der Historie nicht überprüfbar. {}",
                history_issue(issue)
            ),
        ),
        HistoryStatus::Interrupted(issue @ HistoryIssue::Cancelled) => {
            ui.weak(history_issue(issue));
        }
        HistoryStatus::Interrupted(issue) => Severity::Alert.show(
            ui,
            format!("Abruf der Historie unterbrochen. {}", history_issue(issue)),
        ),
    }
}

fn history_issue(issue: HistoryIssue) -> String {
    match issue {
        HistoryIssue::Cancelled => "Abruf der Historie abgebrochen.".to_owned(),
        HistoryIssue::Unavailable => "Keine Daten aus der Quelle verfügbar.".to_owned(),
        HistoryIssue::HttpStatus(code) => format!("Die Quelle meldet HTTP-Status {code}."),
        HistoryIssue::InvalidResponse => "Die Antwort der Quelle ist ungültig.".to_owned(),
        HistoryIssue::InconsistentHistory => {
            "Die Daten der Quelle sind widersprüchlich.".to_owned()
        }
        HistoryIssue::CoverageMismatch => {
            "Die Treffer stimmen nicht mit den Quellenstatistiken überein.".to_owned()
        }
        HistoryIssue::AmbiguousCursor => {
            "Die nächste Seite ist nicht eindeutig bestimmbar.".to_owned()
        }
    }
}
