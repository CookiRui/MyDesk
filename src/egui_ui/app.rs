use egui::{CentralPanel, SidePanel, TopBottomPanel};

use super::handler::EguiHandler;
use super::home_view::HomeView;
use super::session_view::SessionView;
use super::theme;

/// Which top-level view is active.
#[derive(Debug, Clone, PartialEq)]
enum View {
    Home,
    Session { peer_id: String },
}

/// Root application state for the egui-based MyDesk UI.
pub struct MyDeskApp {
    view: View,
    home: HomeView,
    session: Option<SessionView>,
}

impl MyDeskApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            view: View::Home,
            home: HomeView::new(),
            session: None,
        }
    }

    /// Called from HomeView when the user wants to connect to a remote peer.
    fn start_session(&mut self, peer_id: String, ctx: &egui::Context) {
        let handler = EguiHandler::default();
        handler.set_ctx(ctx.clone());
        let session = SessionView::new(peer_id.clone(), handler);
        self.session = Some(session);
        self.view = View::Session { peer_id };
    }

    /// Return to the home screen, dropping any active session.
    fn go_home(&mut self) {
        self.session = None;
        self.view = View::Home;
    }
}

impl eframe::App for MyDeskApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match &self.view {
            View::Home => {
                // Top bar
                TopBottomPanel::top("top_bar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading("MyDesk");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let version = crate::VERSION.to_string();
                            ui.label(
                                egui::RichText::new(format!("v{}", version))
                                    .color(theme::TEXT_SECONDARY)
                                    .small(),
                            );
                        });
                    });
                });

                // Main content
                CentralPanel::default().show(ctx, |ui| {
                    if let Some(peer_id) = self.home.show(ui) {
                        self.start_session(peer_id, ctx);
                    }
                });
            }
            View::Session { peer_id: _ } => {
                // Session top bar with back button
                TopBottomPanel::top("session_bar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("<< Back").clicked() {
                            self.go_home();
                        }
                        if let Some(session) = &self.session {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("Connected to: {}", session.peer_id()))
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if session.is_connected() {
                                ui.label(
                                    egui::RichText::new("  LIVE")
                                        .color(theme::SUCCESS)
                                        .strong(),
                                );
                            }
                        }
                    });
                });

                // Remote desktop view
                CentralPanel::default().show(ctx, |ui| {
                    if let Some(session) = &mut self.session {
                        session.show(ui);
                    }
                });
            }
        }
    }
}
