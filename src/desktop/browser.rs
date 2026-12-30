use eframe::egui::{self, OpenUrl, WidgetText};

use super::messages::{self, Decision};

pub(super) enum LinkKind {
    Transaction,
    Block,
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

    pub(super) fn request(&mut self, ui: &egui::Ui, link: Link) {
        if self.is_pending() {
            return;
        }
        self.pending = Some(link);
        ui.ctx().request_repaint();
    }

    pub(super) fn show_confirmation(&mut self, ui: &egui::Ui) {
        let Some(link) = &self.pending else {
            return;
        };
        match messages::external_link(
            ui,
            &link.target.url,
            matches!(link.kind, LinkKind::Transaction),
        ) {
            Some(Decision::Cancel) => self.pending = None,
            Some(Decision::Confirm { open_in_background }) => {
                let mut link = self.pending.take().expect("displayed browser link");
                link.target.new_tab |= open_in_background;
                ui.open_url(link.target);
            }
            None => return,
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
