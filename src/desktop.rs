use std::collections::HashSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::TryRecvError,
};

use bitcoin_genealogy_explorer::{
    Analysis, AnalysisStart, AnalysisStartProgress, ChainCutoff, HistoryIssue, HistoryProgress,
    HistoryStatus, MainnetAddressError,
    esplora::{HttpNetwork, HttpRoute, TorSocksEndpoint},
};
use eframe::egui;

use crate::{
    data_provider::{DataProvider, ProviderCatalog},
    preferences::{AppSettings, BlockExplorer, ProviderSelectionError},
};

mod analysis_statistics;
mod analysis_view;
mod block_explorer;
mod browser;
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
mod status_bar;
mod theme;
mod tor_checks;

#[cfg(test)]
mod tests;

pub(crate) use display_time::DisplayTimeZone;
use graph_view::GraphView;
use history_loader::{HistoryEvent, HistoryJob, HistoryLoader};
use layer_worker::{LayerEvent, LayerRequest, LayerTrace, LayerWorker};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RouteId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RunId {
    sequence: u64,
    route: Option<RouteId>,
}

struct PendingStart {
    request: AnalysisStart,
    provider: Arc<DataProvider>,
    route: Option<RouteId>,
    confirmation: StartConfirmation,
}

struct AnalysisRun {
    id: RunId,
    label: String,
    example: bool,
}

enum FailedStep {
    Cutoff,
    History,
    Layer(usize),
    TorCheck,
}

pub(crate) struct ExplorerApp {
    providers: ProviderCatalog,
    configured_provider: Option<Arc<DataProvider>>,
    network: Option<HttpNetwork>,
    tor_checks: tor_checks::TorChecks,
    route_id: RouteId,
    next_run: u64,
    unreachable_proxy: Option<(FailedStep, TorSocksEndpoint)>,
    preferences: AppSettings,
    time_zone: DisplayTimeZone,
    settings_dialog: Option<settings::Dialog>,
    browser: browser::Browser,
    run: Option<AnalysisRun>,
    acknowledged_endpoints: HashSet<(String, bool)>,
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
    can_fetch: bool,
}

impl ExplorerApp {
    pub(crate) fn new(
        context: &egui::Context,
        providers: ProviderCatalog,
        time_zone: DisplayTimeZone,
    ) -> Self {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/title-icon.png"))
            .expect("embedded title icon must be a valid PNG");
        let preferences = AppSettings::new(providers.default_selection());
        let network = providers.network(HttpRoute::Direct).ok();
        let configured_provider = providers
            .resolve(&preferences.provider, network.as_ref())
            .ok();
        Self {
            address: String::new(),
            providers,
            configured_provider,
            network,
            tor_checks: tor_checks::TorChecks::default(),
            route_id: RouteId(0),
            next_run: 0,
            unreachable_proxy: None,
            preferences,
            time_zone,
            settings_dialog: None,
            browser: browser::Browser::default(),
            run: None,
            acknowledged_endpoints: HashSet::new(),
            pending_start: None,
            title_icon: load_icon_texture(context, "title_icon", icon),
            welcome_icon: load_icon_texture(context, "welcome_icon", app_icon()),
            analysis: None,
            address_error: None,
            graph_view: GraphView::default(),
            statistics_open: false,
            history_loader: None,
            history_load: HistoryLoad::Idle,
            layer_worker: None,
            layer_trace: LayerTrace::Idle,
        }
    }

    fn network_busy(&self) -> bool {
        self.history_load.is_running()
            || self.layer_trace.is_running()
            || self.pending_start.is_some()
            || self.tor_checks.is_running()
    }

    fn can_load_history(&self) -> bool {
        self.history_load.can_start()
            && !self.network_busy()
            && self.settings_dialog.is_none()
            && !self.browser.is_pending()
            && self.configured_provider.is_some()
            && !self.tor_analysis_blocked()
    }

    fn tor_endpoint(&self) -> Option<TorSocksEndpoint> {
        match self.preferences.route {
            Some(HttpRoute::Tor(endpoint)) => Some(endpoint),
            _ => None,
        }
    }

    fn tor_analysis_blocked(&self) -> bool {
        self.tor_endpoint()
            .is_some_and(|endpoint| self.tor_checks.is_blocked(endpoint))
    }

    fn allows_fetch(&self, route: Option<RouteId>) -> bool {
        self.route_is_current(route) && (route.is_none() || !self.tor_analysis_blocked())
    }

    fn route_is_current(&self, route: Option<RouteId>) -> bool {
        route.is_none_or(|route| route == self.route_id)
    }

    fn accepts_event(&self, id: RunId) -> bool {
        self.route_is_current(id.route) && self.run.as_ref().is_some_and(|run| run.id == id)
    }

    fn load_history(&mut self, context: &egui::Context) {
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
        let provider = Arc::clone(
            self.configured_provider
                .as_ref()
                .expect("configured provider"),
        );
        let route = provider.online_endpoint().map(|_| self.route_id);
        let pending = PendingStart {
            request,
            provider,
            route,
            confirmation: StartConfirmation::ReplaceAnalysis,
        };
        if self.analysis.is_some() {
            self.pending_start = Some(pending);
        } else {
            self.start_with_privacy_notice(pending, context);
        }
    }

    fn start_with_privacy_notice(&mut self, mut pending: PendingStart, context: &egui::Context) {
        if pending.provider.online_endpoint().is_some_and(|endpoint| {
            !self
                .acknowledged_endpoints
                .contains(&(endpoint.to_owned(), self.uses_tor()))
        }) {
            pending.confirmation = StartConfirmation::OnlinePrivacy;
            self.pending_start = Some(pending);
        } else {
            self.start_history(pending, context);
        }
    }

    fn uses_tor(&self) -> bool {
        self.tor_endpoint().is_some()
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
                self.uses_tor(),
            ),
        };
        if let Some(confirmed) = decision
            && let Some(pending) = self.pending_start.take()
        {
            if confirmed {
                match pending.confirmation {
                    StartConfirmation::ReplaceAnalysis => {
                        self.start_with_privacy_notice(pending, ui.ctx());
                    }
                    StartConfirmation::OnlinePrivacy => {
                        let endpoint = pending.provider.online_endpoint().expect("online provider");
                        self.acknowledged_endpoints
                            .insert((endpoint.to_owned(), self.uses_tor()));
                        self.start_history(pending, ui.ctx());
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
            self.providers.default_selection(),
        ));
    }

    fn show_settings(&mut self, ui: &egui::Ui) {
        let busy = self.network_busy();
        let can_check_tor = !busy && self.uses_tor() && self.network.is_some();
        let Some(dialog) = &mut self.settings_dialog else {
            return;
        };
        match dialog.show(
            ui,
            self.time_zone.label(),
            busy,
            can_check_tor,
            &self.preferences,
        ) {
            settings::Action::KeepOpen => return,
            settings::Action::OpenLink(link) => {
                self.browser.request(ui, link, self.uses_tor());
                return;
            }
            settings::Action::Cancel => {}
            settings::Action::CheckTor => self.start_tor_check(ui.ctx()),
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

    fn start_tor_check(&mut self, context: &egui::Context) {
        if self.network_busy() {
            return;
        }
        if let (Some(endpoint), Some(network)) = (self.tor_endpoint(), self.network.clone()) {
            if matches!(self.unreachable_proxy, Some((FailedStep::TorCheck, _))) {
                self.unreachable_proxy = None;
            }
            self.tor_checks.start(
                self.route_id,
                endpoint,
                move || network.check_tor(),
                context.clone(),
            );
        }
    }

    fn apply_settings(&mut self, mut draft: AppSettings) -> Result<(), ProviderSelectionError> {
        draft.normalize_provider(&self.preferences)?;
        let route_changed = draft.route != self.preferences.route;
        if route_changed && self.network_busy() {
            return Err(ProviderSelectionError::NetworkBusy);
        }
        let replace_network = route_changed || (draft.route.is_some() && self.network.is_none());
        let new_network = if replace_network {
            draft
                .route
                .clone()
                .map(|route| self.providers.network(route))
                .transpose()?
        } else {
            None
        };
        let network = if replace_network {
            new_network.as_ref()
        } else {
            self.network.as_ref()
        };
        let provider_changed = draft.provider != self.preferences.provider;
        if replace_network || provider_changed {
            let provider = self.providers.resolve(&draft.provider, network)?;
            if draft.uses_custom_esplora()
                && let Some(endpoint) = provider.online_endpoint()
            {
                draft.provider.custom_esplora_url = endpoint.to_owned();
            }
            if provider_changed && let Some(address) = provider.example_address() {
                self.address = address.to_owned();
                self.address_error = None;
            }
            self.configured_provider = Some(provider);
        }

        if replace_network {
            self.network = new_network;
        }
        if route_changed {
            self.route_id.0 += 1;
            self.unreachable_proxy = None;
            if self.run.as_ref().is_some_and(|run| run.id.route.is_some()) {
                self.history_loader = None;
                self.layer_worker = None;
                if self.analysis.is_some() {
                    self.layer_trace = LayerTrace::RouteChanged;
                }
                if matches!(self.history_load, HistoryLoad::CutoffFailed(_)) {
                    self.history_load = HistoryLoad::Idle;
                }
            }
        }
        self.preferences = draft;
        Ok(())
    }

    fn start_history(&mut self, pending: PendingStart, context: &egui::Context) {
        let PendingStart {
            request,
            provider,
            route,
            ..
        } = pending;
        if !self.allows_fetch(route) || self.network_busy() || !self.history_load.can_start() {
            return;
        }
        let id = RunId {
            sequence: self.next_run,
            route,
        };
        self.next_run += 1;
        self.unreachable_proxy = None;
        self.analysis = None;
        self.graph_view.reset_analysis();
        self.statistics_open = false;
        self.layer_worker = LayerWorker::new(context.clone(), Arc::clone(&provider)).ok();
        self.layer_trace = if self.layer_worker.is_some() {
            LayerTrace::Idle
        } else {
            LayerTrace::Unavailable
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        self.run = Some(AnalysisRun {
            id,
            label: provider.label().to_owned(),
            example: provider.example_address().is_some(),
        });
        let job = HistoryJob {
            run: id,
            request,
            cancelled: Arc::clone(&cancelled),
        };
        self.history_loader = HistoryLoader::start(context.clone(), provider, job).ok();
        self.history_load = if self.history_loader.is_some() {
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
        if !self.history_load.is_running() {
            return;
        }
        let loader = self.history_loader.as_ref().expect("active history worker");
        loop {
            match loader.events.try_recv() {
                Ok((id, event)) if self.accepts_event(id) => match event {
                    HistoryEvent::Progress(update) => {
                        let HistoryLoad::Running {
                            cutoff, progress, ..
                        } = &mut self.history_load
                        else {
                            unreachable!("active history worker");
                        };
                        match update {
                            AnalysisStartProgress::CutoffResolved(block) => *cutoff = Some(block),
                            AnalysisStartProgress::History(update) => *progress = Some(update),
                        }
                    }
                    HistoryEvent::Finished {
                        result,
                        unreachable_proxy,
                    } => {
                        let step = if result.is_ok() {
                            FailedStep::History
                        } else {
                            FailedStep::Cutoff
                        };
                        self.unreachable_proxy = unreachable_proxy.map(|endpoint| (step, endpoint));
                        self.history_load = match result {
                            Ok(analysis) => {
                                self.graph_view.update_layout(analysis.graph());
                                self.analysis = Some(analysis);
                                HistoryLoad::Idle
                            }
                            Err(status) => HistoryLoad::CutoffFailed(status),
                        };
                        context.request_repaint();
                        return;
                    }
                },
                Ok(_) => {}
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
        if !matches!(self.layer_trace, LayerTrace::Idle)
            || self.network_busy()
            || self.settings_dialog.is_some()
        {
            return;
        }
        let Some(run) = self
            .run
            .as_ref()
            .filter(|run| self.allows_fetch(run.id.route))
        else {
            return;
        };
        let Some(analysis) = self
            .analysis
            .as_ref()
            .filter(|analysis| analysis.can_trace())
        else {
            return;
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker = self.layer_worker.as_ref().expect("idle layer worker");
        self.unreachable_proxy = None;
        let request = LayerRequest {
            run: run.id,
            analysis: Arc::clone(analysis),
            layer,
            cancelled: Arc::clone(&cancelled),
        };
        self.layer_trace = if worker.submit(request) {
            LayerTrace::Running {
                layer,
                cancelled,
                progress: None,
            }
        } else {
            LayerTrace::Unavailable
        };
    }

    fn poll_layer(&mut self, context: &egui::Context) {
        let LayerTrace::Running {
            layer,
            ref mut progress,
            ..
        } = self.layer_trace
        else {
            return;
        };
        let worker = self.layer_worker.as_ref().expect("active layer worker");
        *progress = worker.progress();
        loop {
            match worker.results.try_recv() {
                Ok((id, _)) if !self.accepts_event(id) => {}
                Ok((
                    _,
                    LayerEvent::Finished {
                        analysis,
                        unreachable_proxy,
                    },
                )) => {
                    self.unreachable_proxy =
                        unreachable_proxy.map(|endpoint| (FailedStep::Layer(layer), endpoint));
                    self.graph_view.update_layout(analysis.graph());
                    self.analysis = Some(analysis);
                    self.layer_trace = LayerTrace::Idle;
                    context.request_repaint();
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Ok((_, LayerEvent::SourceUnavailable)) | Err(TryRecvError::Disconnected) => {
                    self.layer_trace = LayerTrace::Unavailable;
                    context.request_repaint();
                    return;
                }
            }
        }
    }

    fn show_proxy_failure(&mut self, ui: &mut egui::Ui) {
        let Some((step, endpoint)) = &self.unreachable_proxy else {
            return;
        };
        let step = match step {
            FailedStep::Cutoff => "Stichtagsermittlung".to_owned(),
            FailedStep::History => "Historienabruf".to_owned(),
            FailedStep::Layer(layer) => format!("Layer {layer}"),
            FailedStep::TorCheck => "Tor-Prüfung".to_owned(),
        };
        let endpoint = endpoint.socket_addr();
        let hint = if endpoint.ip().is_loopback() {
            "Prüfe, ob der Tor-Dienst läuft."
        } else {
            "Prüfe, ob der Tor-Dienst läuft, im LAN erreichbar ist und den Zugriff erlaubt."
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                theme::ERROR,
                format!("{step} · SOCKS-Endpunkt {endpoint} ist nicht erreichbar. {hint}"),
            );
            if ui.button("Einstellungen öffnen").clicked() {
                self.open_settings();
            }
        });
    }

    fn address_form(&mut self, ui: &mut egui::Ui) {
        theme::panel(theme::SURFACE)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = ui.label(egui::RichText::new("Mainnet-Adresse").strong());
                let start_label = if self.run.is_some() {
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
                    self.load_history(ui.ctx());
                    ui.ctx().request_repaint();
                }
                if self.configured_provider.is_none()
                    && ui
                        .link("Datenanbieter in den Einstellungen wählen")
                        .clicked()
                {
                    self.open_settings();
                }
                self.show_proxy_failure(ui);
                match &self.history_load {
                    HistoryLoad::Idle => {}
                    HistoryLoad::Running {
                        cancelled,
                        progress,
                        ..
                    } => {
                        show_history_progress(ui, cancelled, *progress);
                    }
                    HistoryLoad::CutoffFailed(_)
                        if matches!(self.unreachable_proxy, Some((FailedStep::Cutoff, _))) => {}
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
                let icon_size = (available_height - text_height - 4.0).clamp(40.0, 144.0);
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
        let label = self
            .run
            .as_ref()
            .map(|run| run.label.as_str())
            .or_else(|| {
                self.configured_provider
                    .as_ref()
                    .map(|provider| provider.label())
            })
            .unwrap_or("Kein Datenanbieter verfügbar");
        let cutoff = match &self.history_load {
            HistoryLoad::Running { cutoff, .. } => *cutoff,
            _ => self.analysis.as_ref().map(|analysis| analysis.cutoff()),
        };
        match cutoff {
            Some(block) => format!(
                "{}  ·  Stichtag: Block {}",
                label,
                output_format::number(block.height)
            ),
            None => label.to_owned(),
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
                theme::progress_bar(ui, Some(fraction)).labelled_by(label.id);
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
        self.poll_history(ui.ctx());
        self.poll_layer(ui.ctx());
        if let Some(report) = self.tor_checks.poll(self.route_id)
            && let Some(endpoint) = report.unreachable_proxy
        {
            self.unreachable_proxy = Some((FailedStep::TorCheck, endpoint));
        }
        if self.uses_tor()
            && (self.history_load.is_running()
                || self.layer_trace.is_running()
                || self.tor_checks.is_running())
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let open_settings = status_bar::show(
            ui,
            self.network.as_ref().and_then(HttpNetwork::socks_status),
            self.tor_endpoint()
                .map(|endpoint| self.tor_checks.status(endpoint)),
            self.tor_analysis_blocked(),
        );
        if open_settings && self.pending_start.is_none() && !self.browser.is_pending() {
            self.open_settings();
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BACKGROUND)
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 14,
                        top: 14,
                        bottom: 2,
                    }),
            )
            .show(ui, |ui| {
                if self.browser.is_pending() {
                    ui.disable();
                }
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
                    let explorer = self
                        .run
                        .as_ref()
                        .and_then(|run| (!run.example).then_some(self.preferences.block_explorer));
                    let can_fetch = !self.network_busy()
                        && self
                            .run
                            .as_ref()
                            .is_some_and(|run| self.allows_fetch(run.id.route));
                    let (requested_layer, browser_link) = analysis_view::show(
                        ui,
                        analysis,
                        self.address.trim(),
                        &mut self.graph_view,
                        &self.layer_trace,
                        &mut self.statistics_open,
                        DisplayOptions {
                            explorer,
                            time_zone: &self.time_zone,
                            can_fetch,
                        },
                    );
                    if let Some(link) = browser_link {
                        self.browser.request(ui, link, self.uses_tor());
                    }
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
                self.browser.show_confirmation(ui);
            });
    }
}
