use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::TryRecvError,
};

use bitcoin_genealogy_explorer::{
    AddressHistorySource, Analysis, ChainCutoff, HistoryIssue, HistoryProgress, HistoryRequest,
    HistoryStatus, MainnetAddressError, Source,
};
use eframe::egui;

mod analysis_statistics;
mod analysis_view;
mod graph_layout;
mod graph_search;
mod graph_view;
mod history_loader;
mod layer_worker;
mod output_details;
mod output_format;
mod theme;

#[cfg(test)]
mod tests;

use graph_view::GraphView;
use history_loader::{HistoryEvent, HistoryJob, HistoryLoader};
use layer_worker::{LayerRequest, LayerTrace, LayerWorker};

pub(crate) const APP_TITLE: &str = "Bitcoin Genealogy Explorer";
pub(crate) const DEFAULT_WINDOW_SIZE: [f32; 2] = [1242.0, 720.0];
const LOAD_HISTORY: &str = "Historie laden";
const HISTORY_LOADING: &str = "Historie wird geladen …";
const CANCEL_HISTORY: &str = "Abbrechen";
const WELCOME_TITLE: &str = "Entdecke die Herkunft von Bitcoin";
const WELCOME_SUMMARY: &str = "Verfolge die Zahlungseingänge einer Bitcoin-Adresse im interaktiven Graphen bis zu den Coinbase-Transaktionen zurück.";

pub(crate) fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/app-icon.png"))
        .expect("embedded app icon must be a valid PNG")
}

fn load_icon_texture(
    context: &egui::Context,
    name: &str,
    icon: egui::IconData,
) -> egui::TextureHandle {
    context.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        ),
        egui::TextureOptions::LINEAR,
    )
}

pub(crate) struct DesktopConfig {
    pub(crate) initial_address: &'static str,
    pub(crate) cutoff: ChainCutoff,
    pub(crate) source_label: &'static str,
}

enum HistoryLoad {
    Idle,
    Running {
        cancelled: Arc<AtomicBool>,
        progress: Option<HistoryProgress>,
    },
    Unavailable,
}

impl HistoryLoad {
    fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }
}

pub(crate) struct ExplorerApp {
    config: DesktopConfig,
    title_icon: egui::TextureHandle,
    welcome_icon: egui::TextureHandle,
    address: String,
    analysis: Option<Arc<Analysis>>,
    address_error: Option<MainnetAddressError>,
    graph_view: GraphView,
    statistics_open: bool,
    history_loader: Option<HistoryLoader>,
    history_load: HistoryLoad,
    layer_worker: Option<LayerWorker>,
    layer_trace: LayerTrace,
}

impl ExplorerApp {
    pub(crate) fn new(
        context: &egui::Context,
        config: DesktopConfig,
        history_source: Box<dyn AddressHistorySource + Send>,
        ancestry_source: Box<dyn Source + Send>,
    ) -> Self {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/title-icon.png"))
            .expect("embedded title icon must be a valid PNG");
        let history_loader = HistoryLoader::new(history_source, context.clone()).ok();
        let history_load = if history_loader.is_some() {
            HistoryLoad::Idle
        } else {
            HistoryLoad::Unavailable
        };
        let layer_worker = LayerWorker::new(ancestry_source, context.clone()).ok();
        let layer_trace = if layer_worker.is_some() {
            LayerTrace::Idle
        } else {
            LayerTrace::Unavailable
        };
        Self {
            address: config.initial_address.to_owned(),
            config,
            title_icon: load_icon_texture(context, "title_icon", icon),
            welcome_icon: load_icon_texture(context, "welcome_icon", app_icon()),
            analysis: None,
            address_error: None,
            graph_view: GraphView::default(),
            statistics_open: false,
            history_loader,
            history_load,
            layer_worker,
            layer_trace,
        }
    }

    fn load_history(&mut self) {
        if !matches!(self.history_load, HistoryLoad::Idle) || self.layer_trace.is_running() {
            return;
        }
        match HistoryRequest::new(&self.address, self.config.cutoff) {
            Ok(request) => {
                self.address_error = None;
                let loader = self.history_loader.as_ref().expect("idle history worker");
                let cancelled = Arc::new(AtomicBool::new(false));
                let job = HistoryJob {
                    request,
                    cancelled: Arc::clone(&cancelled),
                };
                self.history_load = if loader.requests.send(job).is_ok() {
                    HistoryLoad::Running {
                        cancelled,
                        progress: None,
                    }
                } else {
                    HistoryLoad::Unavailable
                };
            }
            Err(error) => self.address_error = Some(error),
        }
    }

    fn poll_history(&mut self, context: &egui::Context) {
        let HistoryLoad::Running {
            cancelled,
            progress,
        } = &mut self.history_load
        else {
            return;
        };
        let loader = self.history_loader.as_ref().expect("active history worker");
        loop {
            match loader.events.try_recv() {
                Ok(HistoryEvent::Progress(update)) => *progress = Some(update),
                Ok(HistoryEvent::Finished(analysis)) => {
                    let cancelled_report = analysis.history_status()
                        == HistoryStatus::Interrupted(HistoryIssue::Cancelled);
                    if !cancelled.load(Ordering::Relaxed)
                        || (cancelled_report
                            && (!analysis.graph().nodes().is_empty() || self.analysis.is_none()))
                    {
                        self.graph_view.reset_analysis(analysis.graph());
                        self.analysis = Some(analysis);
                    }
                    self.history_load = HistoryLoad::Idle;
                    context.request_repaint();
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.history_load = HistoryLoad::Unavailable;
                    context.request_repaint();
                    return;
                }
            }
        }
    }

    fn trace_layer(&mut self, layer: usize) {
        if !matches!(self.layer_trace, LayerTrace::Idle) || self.history_load.is_running() {
            return;
        }
        let Some(analysis) = self
            .analysis
            .as_ref()
            .filter(|analysis| analysis.can_trace())
        else {
            return;
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let worker = self.layer_worker.as_ref().expect("idle layer worker");
        let request = LayerRequest {
            analysis: Arc::clone(analysis),
            layer,
            cancelled: Arc::clone(&cancelled),
            progress: Arc::clone(&progress),
        };
        self.layer_trace = if worker.requests.send(request).is_ok() {
            LayerTrace::Running {
                layer,
                cancelled,
                progress,
            }
        } else {
            LayerTrace::Unavailable
        };
    }

    fn poll_layer(&mut self, context: &egui::Context) {
        if !self.layer_trace.is_running() {
            return;
        }
        let worker = self.layer_worker.as_ref().expect("active layer worker");
        match worker.results.try_recv() {
            Ok(analysis) => {
                self.graph_view.update_layout(analysis.graph());
                self.analysis = Some(analysis);
                self.layer_trace = LayerTrace::Idle;
                context.request_repaint();
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.layer_trace = LayerTrace::Unavailable;
                context.request_repaint();
            }
        }
    }

    fn address_form(&mut self, ui: &mut egui::Ui) {
        theme::panel(theme::SURFACE)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = ui.label(egui::RichText::new("Mainnet-Adresse").strong());
                let submitted = ui
                    .horizontal(|ui| {
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(
                                LOAD_HISTORY.to_owned(),
                                egui::TextStyle::Button.resolve(ui.style()),
                                theme::TEXT,
                            )
                            .size()
                            .x;
                        let button_width = text_width + 2.0 * ui.spacing().button_padding.x + 12.0;
                        let field_width =
                            ui.available_width() - button_width - ui.spacing().item_spacing.x;
                        let field = ui
                            .add(
                                egui::TextEdit::singleline(&mut self.address)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text("Bitcoin-Adresse eingeben")
                                    .margin(egui::Margin::symmetric(8, 5))
                                    .min_size(egui::vec2(0.0, ui.spacing().interact_size.y))
                                    .desired_width(field_width),
                            )
                            .labelled_by(label.id);
                        if field.changed() {
                            self.address_error = None;
                        }
                        ui.add_enabled_ui(
                            matches!(self.history_load, HistoryLoad::Idle)
                                && !self.layer_trace.is_running(),
                            |ui| {
                                ui.add_sized(
                                    [button_width, ui.spacing().interact_size.y],
                                    theme::primary(LOAD_HISTORY),
                                )
                            },
                        )
                        .inner
                        .clicked()
                            || (field.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                    })
                    .inner;
                if submitted {
                    self.load_history();
                }
                match &self.history_load {
                    HistoryLoad::Idle => {}
                    HistoryLoad::Running {
                        cancelled,
                        progress,
                    } => {
                        ui.horizontal_wrapped(|ui| {
                            if cancelled.load(Ordering::Relaxed) {
                                ui.weak("Abbruch angefordert …");
                            } else {
                                ui.label(HISTORY_LOADING);
                                if ui.button(CANCEL_HISTORY).clicked() {
                                    cancelled.store(true, Ordering::Relaxed);
                                    ui.ctx().request_repaint();
                                }
                            }
                            if let Some(progress) = progress {
                                ui.weak(format!(
                                    "Geprüfte Seiten: {} · Gefundene Ausgangs-Outputs: {}",
                                    output_format::number(progress.verified_pages),
                                    output_format::number(progress.starting_outputs),
                                ));
                            }
                        });
                    }
                    HistoryLoad::Unavailable => {
                        ui.colored_label(theme::ERROR, "Die Historienabfrage ist nicht verfügbar.");
                    }
                }
                if let Some(error) = &self.address_error {
                    let message = match error {
                        MainnetAddressError::InvalidAddress => "Ungültige Bitcoin-Adresse.",
                        MainnetAddressError::WrongNetwork => {
                            "Die Adresse gehört nicht zum Bitcoin Mainnet."
                        }
                    };
                    ui.colored_label(theme::ERROR, message);
                }
            });
    }

    fn welcome(&self, ui: &mut egui::Ui) {
        theme::panel(theme::CANVAS).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.vertical_centered(|ui| {
                let mut summary = egui::text::LayoutJob::simple(
                    WELCOME_SUMMARY.to_owned(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    theme::MUTED,
                    ui.available_width().min(440.0),
                );
                summary.halign = egui::Align::Center;
                let summary = ui.fonts_mut(|fonts| fonts.layout_job(summary));

                let icon_gap = 12.0;
                let text_height = ui.text_style_height(&egui::TextStyle::Heading)
                    + summary.size().y
                    + 2.0 * ui.spacing().item_spacing.y
                    + icon_gap;
                let available_height = ui.available_height();
                let icon_size = (available_height - text_height - 8.0).clamp(40.0, 144.0);
                let top_space = (available_height - text_height - icon_size).max(0.0) / 2.0;

                ui.add_space(top_space);
                ui.image((self.welcome_icon.id(), egui::Vec2::splat(icon_size)));
                ui.add_space(icon_gap);
                ui.heading(WELCOME_TITLE);
                ui.label(summary);
            });
        });
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        theme::apply(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BACKGROUND).inner_margin(14))
            .show(ui, |ui| {
                let source = format!(
                    "{}  ·  Stichtag: Block {}",
                    self.config.source_label,
                    output_format::number(self.config.cutoff.height)
                );
                let wide_header = ui.available_width() >= 560.0;
                ui.horizontal(|ui| {
                    ui.image((self.title_icon.id(), egui::Vec2::splat(28.0)));
                    ui.heading(APP_TITLE);
                    if wide_header {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(&source);
                        });
                    }
                });
                if !wide_header {
                    ui.weak(source);
                }
                ui.add_space(4.0);
                self.poll_history(ui.ctx());
                self.poll_layer(ui.ctx());
                self.address_form(ui);
                ui.add_space(4.0);

                if let Some(analysis) = &self.analysis {
                    let requested_layer = analysis_view::show(
                        ui,
                        analysis,
                        self.address.trim(),
                        &mut self.graph_view,
                        &self.layer_trace,
                        self.history_load.is_running(),
                        &mut self.statistics_open,
                    );
                    if let Some(layer) = requested_layer {
                        self.trace_layer(layer);
                        ui.ctx().request_repaint();
                    }
                } else {
                    self.welcome(ui);
                }
            });
    }
}
