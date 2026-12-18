use std::collections::HashSet;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::TryRecvError,
};

use bitcoin_genealogy_explorer::{
    Analysis, AnalysisStart, AnalysisStartProgress, ChainCutoff, HistoryIssue, HistoryProgress,
    HistoryStatus, MainnetAddressError,
};
use eframe::egui;

use crate::{
    data_provider::{DataProvider, ProviderCatalog},
    preferences::{AppSettings, BlockExplorer, ProviderSelection, ProviderSelectionError},
};

mod analysis_statistics;
mod analysis_view;
mod block_explorer;
mod display_time;
mod graph_layer_filter;
mod graph_layout;
mod graph_minimap;
mod graph_search;
mod graph_view;
mod history_loader;
mod layer_worker;
mod output_details;
mod output_format;
mod privacy_notice;
mod restart_notice;
mod settings;
mod theme;

#[cfg(test)]
mod tests;

pub(crate) use display_time::DisplayTimeZone;
use graph_view::GraphView;
use history_loader::{HistoryEvent, HistoryJob, HistoryLoader};
use layer_worker::{LayerCommand, LayerEvent, LayerRequest, LayerTrace, LayerWorker};

pub(crate) const APP_TITLE: &str = "Bitcoin Genealogy Explorer";
pub(crate) const DEFAULT_WINDOW_SIZE: [f32; 2] = [1242.0, 720.0];
const START_ANALYSIS: &str = "Analyse starten";
const RESTART_ANALYSIS: &str = "Neue Analyse starten";
const HISTORY_PROGRESS_LABEL: &str = "Adresshistorie";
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

enum HistoryLoad {
    Idle,
    Running {
        cancelled: Arc<AtomicBool>,
        cutoff: Option<ChainCutoff>,
        progress: Option<HistoryProgress>,
    },
    CutoffFailed(HistoryStatus),
    Unavailable,
}

impl HistoryLoad {
    fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    fn can_start(&self) -> bool {
        matches!(self, Self::Idle | Self::CutoffFailed(_))
    }
}

#[derive(Clone, Copy)]
enum StartConfirmation {
    ReplaceAnalysis,
    OnlinePrivacy,
}

struct PendingStart {
    request: AnalysisStart,
    provider: Arc<DataProvider>,
    confirmation: StartConfirmation,
}

pub(crate) struct ExplorerApp {
    providers: ProviderCatalog,
    configured_provider: Arc<DataProvider>,
    preferences: AppSettings,
    time_zone: DisplayTimeZone,
    settings_dialog: Option<settings::Dialog>,
    run_provider: Option<Arc<DataProvider>>,
    acknowledged_endpoints: HashSet<String>,
    pending_start: Option<PendingStart>,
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

#[derive(Clone, Copy)]
struct DisplayOptions<'a> {
    explorer: Option<BlockExplorer>,
    time_zone: &'a DisplayTimeZone,
}

impl ExplorerApp {
    pub(crate) fn new(
        context: &egui::Context,
        providers: ProviderCatalog,
        time_zone: DisplayTimeZone,
    ) -> Self {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/title-icon.png"))
            .expect("embedded title icon must be a valid PNG");
        let history_loader = HistoryLoader::new(context.clone()).ok();
        let history_load = if history_loader.is_some() {
            HistoryLoad::Idle
        } else {
            HistoryLoad::Unavailable
        };
        let layer_worker = LayerWorker::new(context.clone()).ok();
        let layer_trace = if layer_worker.is_some() {
            LayerTrace::Idle
        } else {
            LayerTrace::Unavailable
        };
        let (default_selection, configured_provider) = providers.default_provider();
        Self {
            address: String::new(),
            providers,
            configured_provider,
            preferences: AppSettings::new(default_selection),
            time_zone,
            settings_dialog: None,
            run_provider: None,
            acknowledged_endpoints: HashSet::new(),
            pending_start: None,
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

    fn can_load_history(&self) -> bool {
        self.history_load.can_start()
            && !self.layer_trace.is_running()
            && self.pending_start.is_none()
            && self.settings_dialog.is_none()
    }

    fn load_history(&mut self) {
        if !self.can_load_history() {
            return;
        }
        let request = match AnalysisStart::new(&self.address) {
            Ok(request) => request,
            Err(error) => {
                self.address_error = Some(error);
                return;
            }
        };
        self.address_error = None;
        let provider = Arc::clone(&self.configured_provider);
        if self.analysis.is_some() {
            self.pending_start = Some(PendingStart {
                request,
                provider,
                confirmation: StartConfirmation::ReplaceAnalysis,
            });
        } else {
            self.start_with_privacy_notice(request, provider);
        }
    }

    fn start_with_privacy_notice(&mut self, request: AnalysisStart, provider: Arc<DataProvider>) {
        if provider
            .online_endpoint()
            .is_some_and(|endpoint| !self.acknowledged_endpoints.contains(endpoint))
        {
            self.pending_start = Some(PendingStart {
                request,
                provider,
                confirmation: StartConfirmation::OnlinePrivacy,
            });
        } else {
            self.start_history(request, provider);
        }
    }

    fn show_start_confirmation(&mut self, ui: &egui::Ui) {
        let Some(pending) = &self.pending_start else {
            return;
        };
        let decision = match pending.confirmation {
            StartConfirmation::ReplaceAnalysis => restart_notice::show(ui),
            StartConfirmation::OnlinePrivacy => privacy_notice::show(
                ui,
                pending.provider.label(),
                pending.provider.online_endpoint().expect("online provider"),
            ),
        };
        if let Some(confirmed) = decision
            && let Some(PendingStart {
                request,
                provider,
                confirmation,
            }) = self.pending_start.take()
        {
            if confirmed {
                match confirmation {
                    StartConfirmation::ReplaceAnalysis => {
                        self.start_with_privacy_notice(request, provider);
                    }
                    StartConfirmation::OnlinePrivacy => {
                        self.acknowledged_endpoints
                            .extend(provider.online_endpoint().map(str::to_owned));
                        self.start_history(request, provider);
                    }
                }
            }
            ui.ctx().request_repaint();
        }
    }

    fn open_settings(&mut self) {
        self.settings_dialog = Some(settings::Dialog::new(
            self.preferences.clone(),
            self.providers.presets(),
        ));
    }

    fn show_settings(&mut self, ui: &egui::Ui) {
        let Some(dialog) = &mut self.settings_dialog else {
            return;
        };
        match dialog.show(ui, self.time_zone.label()) {
            settings::Action::KeepOpen => return,
            settings::Action::Cancel => {}
            settings::Action::Apply(draft) => {
                if let Err(error) = self.apply_settings(draft) {
                    if let Some(dialog) = &mut self.settings_dialog {
                        dialog.set_error(error);
                    }
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        self.settings_dialog = None;
        ui.ctx().request_repaint();
    }

    fn apply_settings(&mut self, mut draft: AppSettings) -> Result<(), ProviderSelectionError> {
        let is_custom = draft.provider.selection == ProviderSelection::CustomEsplora;
        if !is_custom {
            draft.provider.custom_esplora_url =
                self.preferences.provider.custom_esplora_url.clone();
        }
        if draft.provider == self.preferences.provider {
            self.preferences = draft;
            return Ok(());
        }

        let provider = self.providers.resolve(&draft.provider)?;
        if is_custom {
            draft.provider.custom_esplora_url = provider
                .online_endpoint()
                .ok_or(ProviderSelectionError::Unavailable)?
                .to_owned();
        } else if let Some(address) = provider.example_address() {
            self.address = address.to_owned();
            self.address_error = None;
        }
        self.configured_provider = provider;
        self.preferences = draft;
        Ok(())
    }

    fn start_history(&mut self, request: AnalysisStart, provider: Arc<DataProvider>) {
        self.analysis = None;
        self.graph_view.reset_analysis();
        self.statistics_open = false;
        self.layer_trace = if self
            .layer_worker
            .as_ref()
            .is_some_and(|worker| worker.commands.send(LayerCommand::ResetSource).is_ok())
        {
            LayerTrace::Idle
        } else {
            LayerTrace::Unavailable
        };
        let loader = self.history_loader.as_ref().expect("idle history worker");
        let cancelled = Arc::new(AtomicBool::new(false));
        self.run_provider = Some(Arc::clone(&provider));
        let job = HistoryJob {
            request,
            provider,
            cancelled: Arc::clone(&cancelled),
        };
        self.history_load = if loader.requests.send(job).is_ok() {
            HistoryLoad::Running {
                cancelled,
                cutoff: None,
                progress: None,
            }
        } else {
            HistoryLoad::Unavailable
        };
    }

    fn poll_history(&mut self, context: &egui::Context) {
        let HistoryLoad::Running {
            cutoff, progress, ..
        } = &mut self.history_load
        else {
            return;
        };
        let loader = self.history_loader.as_ref().expect("active history worker");
        loop {
            match loader.events.try_recv() {
                Ok(HistoryEvent::Progress(AnalysisStartProgress::CutoffResolved(block))) => {
                    *cutoff = Some(block);
                }
                Ok(HistoryEvent::Progress(AnalysisStartProgress::History(update))) => {
                    *progress = Some(update);
                }
                Ok(HistoryEvent::Finished(Ok(analysis))) => {
                    self.graph_view.update_layout(analysis.graph());
                    self.analysis = Some(analysis);
                    self.history_load = HistoryLoad::Idle;
                    context.request_repaint();
                    return;
                }
                Ok(HistoryEvent::Finished(Err(status))) => {
                    self.history_load = HistoryLoad::CutoffFailed(status);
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
        if !matches!(self.layer_trace, LayerTrace::Idle) || self.pending_start.is_some() {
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
        let activity = Arc::new(Mutex::default());
        let worker = self.layer_worker.as_ref().expect("idle layer worker");
        let request = LayerRequest {
            analysis: Arc::clone(analysis),
            provider: Arc::clone(self.run_provider.as_ref().expect("analysis provider")),
            layer,
            cancelled: Arc::clone(&cancelled),
            activity: Arc::clone(&activity),
        };
        self.layer_trace = if worker.commands.send(LayerCommand::Trace(request)).is_ok() {
            LayerTrace::Running {
                layer,
                cancelled,
                activity,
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
            Ok(LayerEvent::Finished(analysis)) => {
                self.graph_view.update_layout(analysis.graph());
                self.analysis = Some(analysis);
                self.layer_trace = LayerTrace::Idle;
                context.request_repaint();
            }
            Err(TryRecvError::Empty) => {}
            Ok(LayerEvent::SourceUnavailable) | Err(TryRecvError::Disconnected) => {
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
                let start_label = if self.run_provider.is_some() {
                    RESTART_ANALYSIS
                } else {
                    START_ANALYSIS
                };
                let submitted = ui
                    .horizontal(|ui| {
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(
                                start_label.to_owned(),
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
                        ui.add_enabled_ui(self.can_load_history(), |ui| {
                            ui.add_sized(
                                [button_width, ui.spacing().interact_size.y],
                                theme::primary(start_label),
                            )
                        })
                        .inner
                        .clicked()
                            || (field.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                    })
                    .inner;
                if submitted {
                    self.load_history();
                    ui.ctx().request_repaint();
                }
                match &self.history_load {
                    HistoryLoad::Idle => {}
                    HistoryLoad::Running {
                        cancelled,
                        progress,
                        ..
                    } => {
                        show_history_progress(ui, cancelled, *progress);
                    }
                    HistoryLoad::CutoffFailed(status) => {
                        let message = match status {
                            HistoryStatus::Unverifiable(HistoryIssue::Cancelled)
                            | HistoryStatus::Interrupted(HistoryIssue::Cancelled) => {
                                "Ermittlung des Stichtags abgebrochen.".to_owned()
                            }
                            HistoryStatus::Unverifiable(issue)
                            | HistoryStatus::Interrupted(issue) => {
                                format!(
                                    "Stichtag konnte nicht ermittelt werden. {}",
                                    analysis_view::history_issue(*issue)
                                )
                            }
                            HistoryStatus::CompleteAccordingToSource => {
                                "Stichtag konnte nicht ermittelt werden.".to_owned()
                            }
                        };
                        ui.colored_label(theme::ERROR, message);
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

    fn source_status(&self) -> String {
        let provider = self
            .run_provider
            .as_ref()
            .unwrap_or(&self.configured_provider);
        let cutoff = match &self.history_load {
            HistoryLoad::Running { cutoff, .. } => *cutoff,
            _ => self.analysis.as_ref().map(|analysis| analysis.cutoff()),
        };
        match cutoff {
            Some(block) => format!(
                "{}  ·  Stichtag: Block {}",
                provider.label(),
                output_format::number(block.height)
            ),
            None => provider.label().to_owned(),
        }
    }
}

fn show_history_progress(
    ui: &mut egui::Ui,
    cancelled: &AtomicBool,
    progress: Option<HistoryProgress>,
) {
    use output_format::number;

    let (fraction, count) = progress
        .and_then(|progress| progress.block_lists)
        .filter(|blocks| blocks.total > 0)
        .map_or((0.0, "0 %".to_owned()), |blocks| {
            (
                blocks.loaded as f32 / blocks.total as f32,
                format!(
                    "{} von {} Blöcken",
                    number(blocks.loaded),
                    number(blocks.total)
                ),
            )
        });

    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui.button(CANCEL_HISTORY).clicked() && !cancelled.swap(true, Ordering::Relaxed) {
                ui.ctx().request_repaint();
            }
            ui.vertical(|ui| {
                let label = ui
                    .horizontal_wrapped(|ui| {
                        let label = ui.label(egui::RichText::new(HISTORY_PROGRESS_LABEL).strong());
                        ui.weak(count);
                        if cancelled.load(Ordering::Relaxed) {
                            ui.weak("Abbruch angefordert …");
                        }
                        label
                    })
                    .inner;
                ui.visuals_mut().extreme_bg_color = theme::BORDER;
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(ui.available_width())
                        .desired_height(6.0)
                        .fill(if fraction == 0.0 {
                            theme::BORDER
                        } else {
                            theme::ACCENT
                        }),
                )
                .labelled_by(label.id);
            });
        },
    );
    if let Some(progress) =
        progress.filter(|progress| progress.starting_outputs > 0 || progress.verified_pages > 0)
    {
        ui.weak(format!(
            "Gefundene Ausgangs-Outputs: {}",
            number(progress.starting_outputs),
        ));
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        theme::apply(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BACKGROUND).inner_margin(14))
            .show(ui, |ui| {
                self.poll_history(ui.ctx());
                self.poll_layer(ui.ctx());
                let source = self.source_status();
                let wide_header = ui.available_width() >= 720.0;
                ui.horizontal(|ui| {
                    ui.image((self.title_icon.id(), egui::Vec2::splat(28.0)));
                    ui.heading(APP_TITLE);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                self.pending_start.is_none(),
                                theme::toolbar_toggle(
                                    settings::TITLE,
                                    self.settings_dialog.is_some(),
                                ),
                            )
                            .clicked()
                        {
                            self.open_settings();
                        }
                        if wide_header {
                            ui.weak(&source);
                        }
                    });
                });
                if !wide_header {
                    ui.weak(source);
                }
                ui.add_space(4.0);
                self.address_form(ui);
                ui.add_space(4.0);

                if let Some(analysis) = &self.analysis {
                    let explorer = self.run_provider.as_ref().and_then(|provider| {
                        provider
                            .example_address()
                            .is_none()
                            .then_some(self.preferences.block_explorer)
                    });
                    let requested_layer = analysis_view::show(
                        ui,
                        analysis,
                        self.address.trim(),
                        &mut self.graph_view,
                        &self.layer_trace,
                        &mut self.statistics_open,
                        DisplayOptions {
                            explorer,
                            time_zone: &self.time_zone,
                        },
                    );
                    if let Some(layer) = requested_layer {
                        self.trace_layer(layer);
                        ui.ctx().request_repaint();
                    }
                } else if self.history_load.is_running()
                    || matches!(self.history_load, HistoryLoad::CutoffFailed(_))
                {
                    theme::panel(theme::CANVAS).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                    });
                } else {
                    self.welcome(ui);
                }
                self.show_settings(ui);
                self.show_start_confirmation(ui);
            });
    }
}
