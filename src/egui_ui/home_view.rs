use std::collections::HashMap;

use egui::{Align, Layout, RichText, Ui, Vec2};

use super::theme;

/// The home screen: shows local device ID, password, remote ID input, and LAN peer list.
pub struct HomeView {
    /// The remote peer ID the user is typing.
    remote_id_input: String,
    /// Cached local device ID.
    local_id: String,
    /// Cached temporary password.
    temp_password: String,
    /// LAN discovered peers: (id, hostname, platform).
    lan_peers: Vec<(String, String, String)>,
    /// Whether LAN discovery has been kicked off.
    discovery_started: bool,
}

impl HomeView {
    pub fn new() -> Self {
        Self {
            remote_id_input: String::new(),
            local_id: String::new(),
            temp_password: String::new(),
            lan_peers: Vec::new(),
            discovery_started: false,
        }
    }

    /// Render the home view. Returns `Some(peer_id)` if the user wants to connect.
    pub fn show(&mut self, ui: &mut Ui) -> Option<String> {
        let mut connect_to: Option<String> = None;

        // Refresh local info periodically.
        self.refresh_local_info();

        ui.add_space(20.0);

        // -- Local device info section --
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Your Device").color(theme::TEXT_SECONDARY));
            ui.add_space(8.0);

            // ID display
            ui.group(|ui| {
                ui.set_min_width(300.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("ID").color(theme::TEXT_SECONDARY).small());
                    let id_text = if self.local_id.is_empty() {
                        "Loading...".to_string()
                    } else {
                        self.local_id.clone()
                    };
                    ui.label(
                        RichText::new(&id_text)
                            .color(theme::TEXT_PRIMARY)
                            .heading()
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Password")
                            .color(theme::TEXT_SECONDARY)
                            .small(),
                    );
                    let pw_text = if self.temp_password.is_empty() {
                        "------"
                    } else {
                        &self.temp_password
                    };
                    ui.label(
                        RichText::new(pw_text)
                            .color(theme::TEXT_PRIMARY)
                            .monospace(),
                    );
                });
            });
        });

        ui.add_space(24.0);
        ui.separator();
        ui.add_space(16.0);

        // -- Connect to remote section --
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Connect to Remote Desktop").color(theme::TEXT_SECONDARY));
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 360.0).max(0.0) / 2.0);

                let response = ui.add_sized(
                    Vec2::new(240.0, 36.0),
                    egui::TextEdit::singleline(&mut self.remote_id_input)
                        .hint_text("Enter remote ID")
                        .font(egui::TextStyle::Body),
                );

                let enter_pressed =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let connect_clicked = ui
                    .add_sized(
                        Vec2::new(100.0, 36.0),
                        egui::Button::new(
                            RichText::new("Connect").color(egui::Color32::WHITE),
                        )
                        .fill(theme::ACCENT),
                    )
                    .clicked();

                if (enter_pressed || connect_clicked) && !self.remote_id_input.trim().is_empty() {
                    connect_to = Some(self.remote_id_input.trim().to_string());
                }
            });
        });

        ui.add_space(24.0);
        ui.separator();
        ui.add_space(12.0);

        // -- LAN Peers section --
        ui.horizontal(|ui| {
            ui.label(RichText::new("LAN Peers").color(theme::TEXT_SECONDARY));
            if ui.small_button("Refresh").clicked() {
                self.refresh_lan_peers();
            }
        });
        ui.add_space(8.0);

        if self.lan_peers.is_empty() {
            ui.label(
                RichText::new("No peers discovered on local network.")
                    .color(theme::TEXT_SECONDARY)
                    .italics(),
            );
        } else {
            egui::ScrollArea::vertical()
                .max_height(200.0)
                .show(ui, |ui| {
                    for (id, hostname, platform) in &self.lan_peers {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(platform)
                                    .color(theme::TEXT_SECONDARY)
                                    .small(),
                            );
                            ui.label(
                                RichText::new(format!("{} ({})", hostname, id))
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Connect").clicked() {
                                    connect_to = Some(id.clone());
                                }
                            });
                        });
                        ui.separator();
                    }
                });
        }

        connect_to
    }

    fn refresh_local_info(&mut self) {
        if self.local_id.is_empty() {
            self.local_id = hbb_common::config::Config::get_id();
        }
        if self.temp_password.is_empty() {
            self.temp_password = hbb_common::config::Config::get_auto_password(6);
        }
        if !self.discovery_started {
            self.discovery_started = true;
            std::thread::spawn(|| {
                let _ = crate::lan::discover();
            });
        }
    }

    fn refresh_lan_peers(&mut self) {
        std::thread::spawn(|| {
            let _ = crate::lan::discover();
        });
        let peers: Vec<HashMap<&str, String>> = crate::ui_interface::get_lan_peers();
        self.lan_peers = peers
            .into_iter()
            .map(|p| {
                let id = p.get("id").cloned().unwrap_or_default();
                let hostname = p.get("hostname").cloned().unwrap_or_default();
                let platform = p.get("platform").cloned().unwrap_or_default();
                (id, hostname, platform)
            })
            .collect();
    }
}
