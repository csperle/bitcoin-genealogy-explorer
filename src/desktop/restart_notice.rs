use eframe::egui::{self, Align, Align2, Layout, RichText, Stroke, vec2};

use super::theme;

pub(super) const WARNING: &str =
    "Die Ergebnisse der aktuellen Analyse gehen beim Neustart verloren.";
pub(super) const CONTINUE: &str = "Verwerfen und neu starten";

const WARNING_SURFACE: egui::Color32 = egui::Color32::from_rgb(72, 39, 44);
const WARNING_BORDER: egui::Color32 = egui::Color32::from_rgb(141, 74, 77);

pub(super) fn show(ui: &egui::Ui) -> Option<bool> {
    let modal = egui::Modal::new(ui.scope_id().with("restart_notice"))
        .frame(
            theme::panel(theme::SURFACE)
                .inner_margin(20)
                .corner_radius(12)
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(128),
                }),
        )
        .backdrop_color(egui::Color32::from_black_alpha(168))
        .show(ui.ctx(), |contents| {
            contents.set_style(ui.style().clone());
            contents.set_width((ui.ctx().content_rect().width() - 72.0).min(368.0));
            contents.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (icon, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                ui.painter().rect_filled(icon, 10, WARNING_SURFACE);
                ui.painter().text(
                    icon.center(),
                    Align2::CENTER_CENTER,
                    "!",
                    egui::FontId::proportional(24.0),
                    theme::ERROR,
                );
                ui.vertical(|ui| {
                    ui.heading(RichText::new("Neue Analyse starten?").size(20.0).strong());
                    ui.weak(WARNING);
                });
            });
            contents.add_space(8.0);
            contents.separator();
            contents.add_space(6.0);
            contents
                .with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().interact_size.y = 32.0;
                    let confirm = ui
                        .add(
                            egui::Button::new(RichText::new(CONTINUE).color(theme::ERROR).strong())
                                .fill(WARNING_SURFACE)
                                .stroke(Stroke::new(1.0, WARNING_BORDER)),
                        )
                        .clicked();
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
