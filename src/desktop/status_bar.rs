use bitcoin_genealogy_explorer::esplora::{SocksStatus, TorCheckOutcome};
use eframe::egui::{self, Color32, RichText};

use super::{theme, tor_checks::CheckStatus};

pub(super) const BLOCKED: &str = "Online-Analyse für diesen SOCKS-Endpunkt gesperrt";
const YELLOW: Color32 = Color32::from_rgb(255, 216, 102);

pub(super) fn show(
    root: &mut egui::Ui,
    socks: Option<SocksStatus>,
    check: Option<CheckStatus>,
    blocked: bool,
) -> bool {
    egui::Panel::bottom("connection-status")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(if blocked { 44.0 } else { 20.0 })
        .frame(
            egui::Frame::new()
                .fill(theme::SURFACE)
                .inner_margin(egui::Margin::symmetric(14, 2)),
        )
        .show(root, |ui| {
            ui.spacing_mut().interact_size.y = 16.0;
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                socks_led(ui, socks);
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(check) = check {
                        ui.horizontal_wrapped(|ui| {
                            if blocked
                                && matches!(check, CheckStatus::Finished(TorCheckOutcome::Failed))
                            {
                                ui.label(
                                    RichText::new("Zuletzt kein Tor-Ausgang erkannt")
                                        .small()
                                        .weak(),
                                );
                            }
                            ui.label(RichText::new(check_label(check)).small());
                        });
                    }
                    blocked
                        && ui
                            .horizontal_wrapped(|ui| {
                                let open_settings = ui
                                    .link(RichText::new("Tor-Einstellungen öffnen").small())
                                    .clicked();
                                ui.label(RichText::new(BLOCKED).small().color(theme::ERROR));
                                open_settings
                            })
                            .inner
                })
                .inner
            })
            .inner
        })
        .inner
}

fn socks_led(ui: &mut egui::Ui, socks: Option<SocksStatus>) {
    let (color, name) = match socks {
        None => (theme::MUTED, "Tor ausgeschaltet"),
        Some(SocksStatus::Unchecked) => (YELLOW, "SOCKS-Verbindung noch nicht geprüft"),
        Some(SocksStatus::Connecting) => (YELLOW, "SOCKS-Verbindung wird aufgebaut"),
        Some(SocksStatus::Responded) => (theme::SUCCESS, "SOCKS-Verbindung erfolgreich"),
        Some(SocksStatus::ConnectFailed) => {
            (theme::ERROR, "Verbindungsaufbau über SOCKS fehlgeschlagen")
        }
        Some(SocksStatus::Unknown) => (YELLOW, "SOCKS-Zustand nicht bestimmbar"),
    };
    let (rect, led) = ui.allocate_exact_size(egui::vec2(14.0, 16.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
    led.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    led.on_hover_text(name);
}

fn check_label(check: CheckStatus) -> &'static str {
    match check {
        CheckStatus::Unchecked => "Tor-Prüfung noch nicht ausgeführt",
        CheckStatus::Running => "Tor-Prüfung läuft",
        CheckStatus::Finished(TorCheckOutcome::Recognized) => "Tor-Prüfung erfolgreich",
        CheckStatus::Finished(TorCheckOutcome::NotRecognized) => "Tor-Ausgang nicht erkannt",
        CheckStatus::Finished(TorCheckOutcome::Failed) => "Tor-Prüfung fehlgeschlagen",
    }
}
