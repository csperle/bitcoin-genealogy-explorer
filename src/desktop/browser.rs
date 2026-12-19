use eframe::egui::{self, Align, Layout, OpenUrl, RichText, WidgetText};

use super::theme;

pub(super) const TITLE: &str = "Externen Link öffnen";

pub(super) enum LinkKind {
    Transaction,
    Block,
    TorInstallation,
}

pub(super) struct Link {
    kind: LinkKind,
    target: OpenUrl,
}

impl Link {
    pub(super) fn show(
        ui: &mut egui::Ui,
        label: impl Into<WidgetText>,
        url: impl Into<String>,
        kind: LinkKind,
    ) -> Option<Self> {
        let url = url.into();
        activate(ui, label, &url).map(|new_tab| Self {
            kind,
            target: OpenUrl { url, new_tab },
        })
    }
}

#[derive(Default)]
pub(super) struct Browser {
    pending: Option<Link>,
}

impl Browser {
    pub(super) fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn request(&mut self, ui: &egui::Ui, link: Link, via_tor: bool) {
        if self.is_pending() {
            return;
        }
        if via_tor {
            self.pending = Some(link);
            ui.ctx().request_repaint();
        } else {
            ui.open_url(link.target);
        }
    }

    pub(super) fn show_confirmation(&mut self, ui: &egui::Ui) {
        let Some(link) = &self.pending else {
            return;
        };
        let modal = egui::Modal::new(ui.scope_id().with("external_browser"))
            .frame(theme::panel(theme::SURFACE).inner_margin(20))
            .backdrop_color(egui::Color32::from_black_alpha(150));
        // Area ordering survives closing, so a reopened settings dialog can be above this modal.
        ui.ctx().move_to_top(modal.area.layer());
        let modal = modal.show(ui.ctx(), |contents| {
                contents.set_style(ui.style().clone());
                contents.set_width((ui.ctx().content_rect().width() - 72.0).min(424.0));
                contents.heading(RichText::new(TITLE).size(20.0).strong());
                contents.label("Für den Aufruf gelten die Netzwerkeinstellungen deines Browsers. Die Website kann die IP-Adresse deines Browsers erfahren.");
                match link.kind {
                    LinkKind::Transaction => {
                        contents.label("Der Link übermittelt die angezeigte Transaktions-ID an den Explorer.");
                    }
                    LinkKind::Block => {
                        contents.label("Der Link übermittelt den angezeigten Block-Hash an den Explorer.");
                    }
                    LinkKind::TorInstallation => {}
                }
                contents.add_space(6.0);
                let url = &link.target.url;
                let mut text = egui::text::LayoutJob::simple(
                    url.clone(),
                    egui::TextStyle::Monospace.resolve(contents.style()),
                    contents.visuals().hyperlink_color,
                    contents.available_width(),
                );
                text.wrap.break_anywhere = true;
                let confirm = activate(contents, text, url);
                contents.add_space(6.0);
                let cancel = contents
                    .with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.button("Abbrechen").clicked()
                    })
                    .inner;
                (confirm, cancel)
            });
        if !modal.is_top_modal {
            ui.ctx().request_repaint();
            return;
        }
        let (confirm, cancel) = modal.inner;
        if cancel || modal.should_close() {
            self.pending = None;
        } else if let Some(new_tab) = confirm {
            let mut link = self.pending.take().expect("displayed browser link");
            link.target.new_tab |= new_tab;
            ui.open_url(link.target);
        } else {
            return;
        }
        ui.ctx().request_repaint();
    }
}

fn activate(ui: &mut egui::Ui, label: impl Into<WidgetText>, url: &str) -> Option<bool> {
    let response = ui.link(label);
    let response = if ui.style().url_in_tooltip {
        response.on_hover_text(url)
    } else {
        response
    };
    if response.clicked_with_open_in_background() {
        Some(true)
    } else {
        response.clicked().then_some(false)
    }
}
