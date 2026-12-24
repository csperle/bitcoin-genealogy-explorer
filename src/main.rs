use std::time::Duration;

use bitcoin_genealogy_explorer::esplora::{HttpNetwork, HttpRoute};
use eframe::egui;

mod data_provider;
mod desktop;
mod example;
mod preferences;

use data_provider::ProviderCatalog;
use desktop::{DisplayTimeZone, ExplorerApp};

fn http_network(route: HttpRoute) -> std::io::Result<HttpNetwork> {
    HttpNetwork::new(route, Duration::from_secs(15))
}

fn provider_catalog() -> ProviderCatalog {
    ProviderCatalog::built_in(http_network)
}

fn create_app(context: &egui::Context) -> ExplorerApp {
    ExplorerApp::new(context, provider_catalog(), DisplayTimeZone::system())
}

fn main() -> eframe::Result {
    eframe::run_native(
        desktop::APP_TITLE,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title(desktop::APP_TITLE)
                .with_icon(desktop::app_icon())
                .with_decorations(true)
                .with_inner_size(desktop::DEFAULT_WINDOW_SIZE)
                .with_min_inner_size([500.0, 360.0]),
            ..Default::default()
        },
        Box::new(|creation| Ok(Box::new(create_app(&creation.egui_ctx)))),
    )
}
