use eframe::egui;

mod desktop;
mod example;

use desktop::{DesktopConfig, ExplorerApp};
use example::ExampleSource;

fn main() -> eframe::Result {
    eframe::run_native(
        desktop::APP_TITLE,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title(desktop::APP_TITLE)
                .with_icon(desktop::app_icon())
                .with_decorations(true)
                .with_inner_size([1120.0, 720.0])
                .with_min_inner_size([500.0, 360.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            let app = ExplorerApp::new(
                &creation.egui_ctx,
                DesktopConfig {
                    initial_address: example::ADDRESS,
                    cutoff: example::CUTOFF,
                    source_label: "Offline-Beispiel",
                    output_labels: example::output_labels(),
                },
                Box::new(ExampleSource::default()),
                Box::new(ExampleSource::default()),
            );
            Ok(Box::new(app))
        }),
    )
}
