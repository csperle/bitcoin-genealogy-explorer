use bitcoin_genealogy_explorer::esplora::{SocksStatus, TorCheckOutcome};
use eframe::egui::{self, Color32, Pos2, RichText, vec2};

use super::{theme, tor_checks::CheckStatus};

pub(super) const BLOCKED: &str = "Online-Analyse für diesen SOCKS-Endpunkt gesperrt";
const YELLOW: Color32 = Color32::from_rgb(255, 216, 102);

pub(super) fn show(
    root: &mut egui::Ui,
    status: &str,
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
                .inner_margin(egui::Margin::symmetric(14, 1)),
        )
        .show(root, |ui| {
            ui.spacing_mut().interact_size.y = 16.0;
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(status).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    socks_led(ui, socks);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(check) = check {
                            ui.horizontal_wrapped(|ui| {
                                if blocked
                                    && matches!(
                                        check,
                                        CheckStatus::Finished(TorCheckOutcome::Failed)
                                    )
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
    let (rect, led) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    paint_led(ui.painter(), rect.center(), rect.width() / 2.0, color);
    led.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    led.on_hover_text(name);
}

fn paint_led(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    const SEGMENTS: u32 = 24;

    painter.circle_filled(center, radius, theme::BORDER);
    let lens_center = center - radius * vec2(0.0, 0.07);
    painter.circle_filled(lens_center, radius * 0.95, theme::CANVAS);

    let highlight = lens_center - radius * vec2(0.25, 0.26);
    let mut lens = egui::Mesh::default();
    lens.colored_vertex(highlight, color.lerp_to_gamma(Color32::WHITE, 0.85));

    for (ring_center, radius, shade) in [
        (
            lens_center - radius * vec2(0.10, 0.12),
            radius * 0.50,
            color,
        ),
        (
            lens_center,
            radius * 0.82,
            color.lerp_to_gamma(theme::CANVAS, 0.66),
        ),
    ] {
        for segment in 0..SEGMENTS {
            let angle = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            lens.colored_vertex(ring_center + radius * egui::Vec2::angled(angle), shade);
        }
    }

    for segment in 0..SEGMENTS {
        let inner = 1 + segment;
        let next_inner = 1 + (segment + 1) % SEGMENTS;
        let outer = inner + SEGMENTS;
        let next_outer = next_inner + SEGMENTS;
        lens.add_triangle(0, inner, next_inner);
        lens.add_triangle(inner, outer, next_outer);
        lens.add_triangle(inner, next_outer, next_inner);
    }

    painter.add(egui::Shape::mesh(lens));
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
