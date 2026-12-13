use eframe::egui;

const APP_TITLE: &str = "Bitcoin Genealogy Explorer";

fn main() -> eframe::Result {
    eframe::run_native(
        APP_TITLE,
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::new(ExplorerApp))),
    )
}

struct ExplorerApp;

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_| {});
    }
}

#[cfg(test)]
mod tests {
    use super::ExplorerApp;
    use egui_kittest::Harness;

    #[test]
    fn initial_window_renders_headlessly() {
        let mut harness = Harness::new_eframe(|_| ExplorerApp);
        harness.run();
    }
}
