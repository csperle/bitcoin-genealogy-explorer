use bitcoin_genealogy_explorer::esplora::{SocksStatus, TorCheckOutcome, TorSocksEndpoint};
use eframe::egui::{self, Color32, Pos2, RichText, vec2};

use super::{
    messages::{SOCKS_FAILED, SOCKS_UNKNOWN, Severity, TOR_CHECK_FAILED, TOR_EXIT_NOT_RECOGNIZED},
    theme,
    tor_checks::CheckStatus,
};

pub(super) use super::messages::TOR_BLOCKED as BLOCKED;

const CHECK_NOW: &str = "Jetzt prüfen";
const CHECK_AGAIN: &str = "Erneut prüfen";
const BUSY_HINT: &str = "Warte auf den Abschluss des laufenden Auftrags.";
const YELLOW: Color32 = Color32::from_rgb(255, 216, 102);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Action {
    #[default]
    None,
    CheckTor,
}

pub(super) struct TorView {
    pub(super) endpoint: Option<TorSocksEndpoint>,
    pub(super) socks: Option<SocksStatus>,
    pub(super) check: Option<CheckStatus>,
    pub(super) blocked: bool,
    pub(super) can_check: bool,
}

struct Presentation {
    led_color: Color32,
    led_name: &'static str,
    tooltip: String,
    message: Option<String>,
    message_color: Color32,
    primary: Option<&'static str>,
}

pub(super) fn show(root: &mut egui::Ui, status: &str, tor: TorView) -> Action {
    let presentation = present(&tor);
    let can_check = tor.can_check;
    egui::Panel::bottom("connection-status")
        .resizable(false)
        .show_separator_line(false)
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
                    socks_led(ui, &presentation);
                    let mut action = Action::None;
                    if let Some(primary) = presentation.primary
                        && action_link(ui, primary, can_check)
                    {
                        action = Action::CheckTor;
                    }
                    if let Some(message) = &presentation.message {
                        ui.add(
                            egui::Label::new(
                                RichText::new(message)
                                    .small()
                                    .color(presentation.message_color),
                            )
                            .truncate(),
                        );
                    }
                    action
                })
                .inner
            })
            .inner
        })
        .inner
}

fn action_link(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Link::new(RichText::new(label).small()))
        .on_disabled_hover_text(BUSY_HINT)
        .clicked()
}

fn present(tor: &TorView) -> Presentation {
    let Some(endpoint) = tor.endpoint else {
        return Presentation {
            led_color: theme::MUTED,
            led_name: "Tor ausgeschaltet",
            tooltip: "Tor ausgeschaltet".to_owned(),
            message: None,
            message_color: theme::TEXT,
            primary: None,
        };
    };
    let socks = tor.socks.unwrap_or(SocksStatus::Unchecked);
    let check = tor.check.unwrap_or(CheckStatus::Unchecked);
    let connection = connection_label(socks);
    let check_lines = check_lines(check, tor.blocked);
    let mut tooltip = format!("SOCKS-Endpunkt {}", endpoint.socket_addr());
    tooltip.push('\n');
    tooltip.push_str(connection);
    for line in check_lines {
        tooltip.push('\n');
        tooltip.push_str(line);
    }

    let (led_color, led_name, message_color, message, primary) =
        if matches!(check, CheckStatus::Running) {
            let message = if tor.blocked {
                "Tor-Verbindung wird geprüft… · Analyse gesperrt"
            } else {
                "Tor-Verbindung wird geprüft…"
            };
            (
                YELLOW,
                "Tor-Verbindung wird geprüft",
                theme::MUTED,
                message.to_owned(),
                None,
            )
        } else if tor.blocked {
            (
                Severity::Alert.color(),
                TOR_EXIT_NOT_RECOGNIZED,
                Severity::Alert.color(),
                BLOCKED.to_owned(),
                Some(CHECK_AGAIN),
            )
        } else {
            match (socks, check) {
                (SocksStatus::ConnectFailed, finished) => {
                    let message = if matches!(
                        finished,
                        CheckStatus::Finished(result) if result.unreachable_proxy
                    ) {
                        format!("SOCKS {} nicht erreichbar", endpoint.socket_addr())
                    } else {
                        SOCKS_FAILED.to_owned()
                    };
                    (
                        Severity::Alert.color(),
                        SOCKS_FAILED,
                        Severity::Alert.color(),
                        message,
                        Some(CHECK_AGAIN),
                    )
                }
                (SocksStatus::Connecting, _) => (
                    YELLOW,
                    "SOCKS-Verbindung wird aufgebaut",
                    theme::MUTED,
                    "SOCKS-Verbindung wird aufgebaut…".to_owned(),
                    None,
                ),
                (SocksStatus::Unknown, _) => (
                    YELLOW,
                    SOCKS_UNKNOWN,
                    Severity::Warning.color(),
                    SOCKS_UNKNOWN.to_owned(),
                    Some(CHECK_AGAIN),
                ),
                (_, CheckStatus::Finished(result))
                    if matches!(result.outcome, TorCheckOutcome::Failed) =>
                {
                    (
                        YELLOW,
                        TOR_CHECK_FAILED,
                        Severity::Warning.color(),
                        TOR_CHECK_FAILED.to_owned(),
                        Some(CHECK_AGAIN),
                    )
                }
                (_, CheckStatus::Finished(result))
                    if matches!(result.outcome, TorCheckOutcome::Recognized) =>
                {
                    (
                        theme::SUCCESS,
                        "Tor-Verbindung bestätigt",
                        theme::SUCCESS,
                        "Tor-Verbindung bestätigt".to_owned(),
                        None,
                    )
                }
                (SocksStatus::Responded, _) => (
                    theme::SUCCESS,
                    "SOCKS-Verbindung erfolgreich",
                    theme::TEXT,
                    "SOCKS-Verbindung erreichbar · Tor-Ausgang nicht geprüft".to_owned(),
                    Some(CHECK_NOW),
                ),
                _ => (
                    YELLOW,
                    "Tor-Verbindung noch nicht geprüft",
                    theme::TEXT,
                    "Tor-Verbindung noch nicht geprüft".to_owned(),
                    Some(CHECK_NOW),
                ),
            }
        };

    Presentation {
        led_color,
        led_name,
        tooltip,
        message: Some(message),
        message_color,
        primary,
    }
}

fn connection_label(socks: SocksStatus) -> &'static str {
    match socks {
        SocksStatus::Unchecked => "SOCKS-Verbindung noch nicht geprüft",
        SocksStatus::Connecting => "SOCKS-Verbindung wird aufgebaut",
        SocksStatus::Responded => "SOCKS-Verbindung erfolgreich",
        SocksStatus::ConnectFailed => SOCKS_FAILED,
        SocksStatus::Unknown => SOCKS_UNKNOWN,
    }
}

fn check_lines(check: CheckStatus, blocked: bool) -> Vec<&'static str> {
    match check {
        CheckStatus::Unchecked => vec!["Tor-Prüfung noch nicht ausgeführt"],
        CheckStatus::Running => vec!["Tor-Prüfung läuft"],
        CheckStatus::Finished(result) => match result.outcome {
            TorCheckOutcome::Recognized => vec!["Tor-Prüfung erfolgreich"],
            TorCheckOutcome::NotRecognized => vec![TOR_EXIT_NOT_RECOGNIZED],
            TorCheckOutcome::Failed if blocked => {
                vec!["Zuletzt kein Tor-Ausgang erkannt", TOR_CHECK_FAILED]
            }
            TorCheckOutcome::Failed => vec![TOR_CHECK_FAILED],
        },
    }
}

fn socks_led(ui: &mut egui::Ui, presentation: &Presentation) {
    let (rect, led) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
    paint_led(
        ui.painter(),
        rect.center(),
        rect.width() / 2.0,
        presentation.led_color,
    );
    led.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, presentation.led_name));
    led.on_hover_text(&presentation.tooltip);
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

#[cfg(test)]
mod tests {
    use bitcoin_genealogy_explorer::esplora::TorCheckOutcome;

    use super::*;
    use crate::desktop::tor_checks::CheckResult;

    fn endpoint() -> TorSocksEndpoint {
        TorSocksEndpoint::new("127.0.0.1".parse().unwrap(), 9050).unwrap()
    }

    fn finished(outcome: TorCheckOutcome) -> CheckStatus {
        CheckStatus::Finished(CheckResult {
            outcome,
            unreachable_proxy: false,
        })
    }

    fn view(socks: SocksStatus, check: CheckStatus, blocked: bool) -> TorView {
        TorView {
            endpoint: Some(endpoint()),
            socks: Some(socks),
            check: Some(check),
            blocked,
            can_check: true,
        }
    }

    #[test]
    fn presents_every_tor_state_with_message_and_available_action() {
        let off = present(&TorView {
            endpoint: None,
            socks: None,
            check: None,
            blocked: false,
            can_check: false,
        });
        assert_eq!(off.led_name, "Tor ausgeschaltet");
        assert_eq!(off.tooltip, "Tor ausgeschaltet");
        assert!(off.message.is_none());
        assert!(off.primary.is_none());

        let unchecked = present(&view(SocksStatus::Unchecked, CheckStatus::Unchecked, false));
        assert_eq!(unchecked.led_name, "Tor-Verbindung noch nicht geprüft");
        assert_eq!(
            unchecked.message.as_deref(),
            Some("Tor-Verbindung noch nicht geprüft")
        );
        assert_eq!(unchecked.primary, Some("Jetzt prüfen"));
        assert!(unchecked.tooltip.contains("SOCKS-Endpunkt 127.0.0.1:9050"));
        assert!(
            unchecked
                .tooltip
                .contains("SOCKS-Verbindung noch nicht geprüft")
        );
        assert!(
            unchecked
                .tooltip
                .contains("Tor-Prüfung noch nicht ausgeführt")
        );

        let running = present(&view(SocksStatus::Unchecked, CheckStatus::Running, false));
        assert_eq!(running.led_name, "Tor-Verbindung wird geprüft");
        assert_eq!(
            running.message.as_deref(),
            Some("Tor-Verbindung wird geprüft…")
        );
        assert!(running.primary.is_none());
        assert!(running.tooltip.contains("Tor-Prüfung läuft"));

        let connecting = present(&view(
            SocksStatus::Connecting,
            CheckStatus::Unchecked,
            false,
        ));
        assert_eq!(connecting.led_name, "SOCKS-Verbindung wird aufgebaut");
        assert_eq!(
            connecting.message.as_deref(),
            Some("SOCKS-Verbindung wird aufgebaut…")
        );
        assert!(connecting.primary.is_none());

        let responded = present(&view(SocksStatus::Responded, CheckStatus::Unchecked, false));
        assert_eq!(responded.led_name, "SOCKS-Verbindung erfolgreich");
        assert_eq!(
            responded.message.as_deref(),
            Some("SOCKS-Verbindung erreichbar · Tor-Ausgang nicht geprüft")
        );
        assert_eq!(responded.primary, Some("Jetzt prüfen"));

        let recognized = present(&view(
            SocksStatus::Responded,
            finished(TorCheckOutcome::Recognized),
            false,
        ));
        assert_eq!(recognized.led_name, "Tor-Verbindung bestätigt");
        assert_eq!(
            recognized.message.as_deref(),
            Some("Tor-Verbindung bestätigt")
        );
        assert!(recognized.primary.is_none());
        assert!(recognized.tooltip.contains("Tor-Prüfung erfolgreich"));

        let rejected = present(&view(
            SocksStatus::Responded,
            finished(TorCheckOutcome::NotRecognized),
            true,
        ));
        assert_eq!(rejected.led_name, "Tor-Ausgang nicht erkannt");
        assert_eq!(rejected.message.as_deref(), Some(BLOCKED));
        assert_eq!(rejected.primary, Some("Erneut prüfen"));

        let rejected_after_failure = present(&view(
            SocksStatus::Responded,
            finished(TorCheckOutcome::Failed),
            true,
        ));
        assert_eq!(rejected_after_failure.message.as_deref(), Some(BLOCKED));
        assert!(
            rejected_after_failure
                .tooltip
                .contains("Zuletzt kein Tor-Ausgang erkannt")
        );
        assert!(
            rejected_after_failure
                .tooltip
                .contains("Tor-Prüfung fehlgeschlagen")
        );

        let rechecking_blocked = present(&view(SocksStatus::Responded, CheckStatus::Running, true));
        assert_eq!(rechecking_blocked.led_name, "Tor-Verbindung wird geprüft");
        assert_eq!(
            rechecking_blocked.message.as_deref(),
            Some("Tor-Verbindung wird geprüft… · Analyse gesperrt")
        );
        assert!(rechecking_blocked.primary.is_none());

        let failed = present(&view(
            SocksStatus::Responded,
            finished(TorCheckOutcome::Failed),
            false,
        ));
        assert_eq!(failed.led_name, "Tor-Prüfung fehlgeschlagen");
        assert_eq!(failed.led_color, YELLOW);
        assert_eq!(failed.message_color, Severity::Warning.color());
        assert_eq!(
            failed.message.as_deref(),
            Some("Tor-Prüfung fehlgeschlagen")
        );
        assert_eq!(failed.primary, Some("Erneut prüfen"));

        let unreachable = present(&view(
            SocksStatus::ConnectFailed,
            CheckStatus::Finished(CheckResult {
                outcome: TorCheckOutcome::Failed,
                unreachable_proxy: true,
            }),
            false,
        ));
        assert_eq!(
            unreachable.led_name,
            "Verbindungsaufbau über SOCKS fehlgeschlagen"
        );
        assert_eq!(
            unreachable.message.as_deref(),
            Some("SOCKS 127.0.0.1:9050 nicht erreichbar")
        );
        assert_eq!(unreachable.primary, Some("Erneut prüfen"));

        let unknown = present(&view(SocksStatus::Unknown, CheckStatus::Unchecked, false));
        assert_eq!(unknown.led_name, "SOCKS-Zustand nicht bestimmbar");
        assert_eq!(unknown.led_color, YELLOW);
        assert_eq!(unknown.message_color, Severity::Warning.color());
        assert_eq!(unknown.primary, Some("Erneut prüfen"));
    }

    #[test]
    fn connection_failures_are_only_called_unreachable_with_proxy_evidence() {
        let neutral = present(&view(
            SocksStatus::ConnectFailed,
            finished(TorCheckOutcome::Failed),
            false,
        ));
        assert_eq!(
            neutral.message.as_deref(),
            Some("Verbindungsaufbau über SOCKS fehlgeschlagen")
        );
        assert_eq!(
            neutral.led_name,
            "Verbindungsaufbau über SOCKS fehlgeschlagen"
        );
        assert_eq!(neutral.primary, Some("Erneut prüfen"));

        let before_check = present(&view(
            SocksStatus::ConnectFailed,
            CheckStatus::Unchecked,
            false,
        ));
        assert_eq!(
            before_check.message.as_deref(),
            Some("Verbindungsaufbau über SOCKS fehlgeschlagen")
        );
    }

    #[test]
    fn connection_observation_precedes_check_outcome_unless_check_is_running() {
        for socks in [
            SocksStatus::ConnectFailed,
            SocksStatus::Connecting,
            SocksStatus::Unknown,
        ] {
            let presented = present(&view(socks, finished(TorCheckOutcome::Recognized), false));
            assert_ne!(presented.led_name, "Tor-Verbindung bestätigt");
            assert_ne!(presented.message_color, theme::SUCCESS);
        }

        let running = present(&view(
            SocksStatus::ConnectFailed,
            CheckStatus::Running,
            false,
        ));
        assert_eq!(running.led_name, "Tor-Verbindung wird geprüft");
        assert_eq!(running.led_color, YELLOW);

        let blocked_running = present(&view(SocksStatus::Responded, CheckStatus::Running, true));
        assert_eq!(blocked_running.led_name, "Tor-Verbindung wird geprüft");
        assert_eq!(blocked_running.led_color, YELLOW);
    }
}
