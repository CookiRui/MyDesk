mod app;
mod handler;
mod home_view;
mod session_view;
mod theme;

pub use handler::EguiHandler;

pub fn start(_args: &mut [String]) {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MyDesk")
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([480.0, 360.0]),
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "MyDesk",
        native_options,
        Box::new(|cc| Ok(Box::new(app::MyDeskApp::new(cc)))),
    ) {
        hbb_common::log::error!("Failed to start MyDesk UI: {}", e);
    }
}
