use eframe::egui::{self, Align, Layout, RichText};

use super::theme;

pub(super) const TITLE: &str = "Datenschutz bei der Online-Analyse";
pub(super) const CONTINUE: &str = "Online-Analyse starten";

pub(super) fn show(ui: &egui::Ui, provider: &str, endpoint: &str, via_tor: bool) -> Option<bool> {
    let modal = egui::Modal::new(ui.scope_id().with("privacy_notice"))
        .frame(theme::panel(theme::SURFACE).inner_margin(20))
        .backdrop_color(egui::Color32::from_black_alpha(150))
        .show(ui.ctx(), |contents| {
            contents.set_style(ui.style().clone());
            contents.set_width((ui.ctx().content_rect().width() - 72.0).min(396.0));
            contents.heading(RichText::new(TITLE).size(20.0).strong());
            contents.add_space(4.0);
            contents.label(if via_tor {
                "Der Anbieter kann die über Tor abgefragten Bitcoin-Adressen und Transaktions-IDs sehen."
            } else {
                "Bei einer direkten Verbindung kann der Anbieter deine IP-Adresse, die abgefragten Bitcoin-Adressen und Transaktions-IDs sehen."
            });
            contents.add_space(6.0);
            theme::panel(theme::CANVAS).show(contents, |ui| {
                ui.set_min_width(ui.available_width());
                ui.weak("Datenanbieter");
                ui.label(RichText::new(provider).strong());
                egui::ScrollArea::vertical()
                    .max_height(48.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(endpoint).monospace().color(theme::MUTED));
                    });
            });
            contents.add_space(10.0);
            contents
                .with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm = ui.add(theme::primary(CONTINUE)).clicked();
                    let cancel = ui.button("Abbrechen").clicked();
                    (confirm, cancel)
                })
                .inner
        });
    let (confirm, cancel) = modal.inner;
    if confirm {
        Some(true)
    } else if cancel || modal.should_close() {
        Some(false)
    } else {
        None
    }
}
