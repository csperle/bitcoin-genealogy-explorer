use eframe::egui;

mod data_provider;
mod desktop;
mod example;

use data_provider::DataProvider;
use desktop::ExplorerApp;

fn create_app(context: &egui::Context) -> std::io::Result<ExplorerApp> {
    let (default_provider, additional_providers) = DataProvider::presets()?;
    Ok(ExplorerApp::new(
        context,
        default_provider,
        additional_providers,
    ))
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
        Box::new(|creation| Ok(Box::new(create_app(&creation.egui_ctx)?))),
    )
}
