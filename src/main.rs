use eframe::egui;

mod desktop;
mod example;

use desktop::{DataProvider, ExplorerApp};
use example::ExampleSource;

const OFFLINE_PROVIDER: &str = "Offline-Beispieldaten";

fn example_provider() -> DataProvider {
    DataProvider::new(OFFLINE_PROVIDER, None, ExampleSource::default(), |_| {
        Ok(Box::new(ExampleSource::default()))
    })
    .with_example_data()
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
        Box::new(|creation| {
            let app =
                ExplorerApp::new(&creation.egui_ctx, example::ADDRESS, example_provider(), []);
            Ok(Box::new(app))
        }),
    )
}
