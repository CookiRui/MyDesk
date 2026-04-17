use egui::{ColorImage, RichText, TextureHandle, TextureOptions, Ui, Vec2};
use std::sync::{
    atomic::AtomicUsize,
    Arc, RwLock,
};

use hbb_common::{
    log,
    rendezvous_proto::ConnType,
};

use crate::client::Data;
use crate::ui_session_interface::Session;

use super::handler::{EguiHandler, UiEvent};
use super::theme;

/// Remote desktop session view: renders the remote screen and forwards input.
pub struct SessionView {
    peer_id: String,
    handler: EguiHandler,
    session: Session<EguiHandler>,
    /// Texture handle for the remote screen (lazily created on first frame).
    screen_texture: Option<TextureHandle>,
    /// Current remote display dimensions.
    display_w: u32,
    display_h: u32,
    /// Status message shown during connection.
    status_msg: String,
    /// Message box content if any.
    msgbox: Option<MsgBox>,
    /// Whether the session is fully connected.
    connected: bool,
    /// Whether io_loop has been started.
    started: bool,
}

struct MsgBox {
    title: String,
    text: String,
    link: String,
}

impl SessionView {
    pub fn new(peer_id: String, handler: EguiHandler) -> Self {
        // Create the Session, mirroring SciterSession::new().
        let session: Session<EguiHandler> = Session {
            password: String::new(),
            args: Vec::new(),
            server_keyboard_enabled: Arc::new(RwLock::new(true)),
            server_file_transfer_enabled: Arc::new(RwLock::new(true)),
            server_clipboard_enabled: Arc::new(RwLock::new(true)),
            reconnect_count: Arc::new(AtomicUsize::new(0)),
            ui_handler: handler.clone(),
            ..Default::default()
        };

        // Initialize the login config handler with the peer ID.
        session
            .lc
            .write()
            .unwrap()
            .initialize(peer_id.clone(), ConnType::DEFAULT_CONN, None, false, None, None, None);

        Self {
            peer_id,
            handler,
            session,
            screen_texture: None,
            display_w: 0,
            display_h: 0,
            status_msg: "Connecting...".to_string(),
            msgbox: None,
            connected: false,
            started: false,
        }
    }

    pub fn peer_id(&self) -> &str {
        &self.peer_id
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Start the io_loop in a background thread (called once).
    fn ensure_started(&mut self) {
        if self.started {
            return;
        }
        self.started = true;

        // Start the connection via reconnect(), which spawns io_loop in a thread.
        self.session.reconnect(false);
        log::info!("Session io_loop started for peer: {}", self.peer_id);
    }

    pub fn show(&mut self, ui: &mut Ui) {
        // Ensure the connection is started on first render.
        self.ensure_started();

        // Process pending events from the handler.
        self.process_events();

        if !self.connected {
            // Show connecting status.
            ui.vertical_centered(|ui| {
                ui.add_space(100.0);
                ui.spinner();
                ui.add_space(12.0);
                ui.label(
                    RichText::new(&self.status_msg)
                        .color(theme::TEXT_SECONDARY)
                        .heading(),
                );
            });
            return;
        }

        // Show message box overlay if present.
        if let Some(msgbox) = &self.msgbox {
            let title = msgbox.title.clone();
            let text = msgbox.text.clone();
            let link = msgbox.link.clone();
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.group(|ui| {
                    ui.label(RichText::new(&title).strong().heading());
                    ui.add_space(8.0);
                    ui.label(&text);
                    if !link.is_empty() {
                        ui.hyperlink(&link);
                    }
                    if ui.button("OK").clicked() {
                        self.msgbox = None;
                    }
                });
            });
            return;
        }

        // Render the remote desktop frame.
        self.render_remote_screen(ui);
    }

    fn process_events(&mut self) {
        let events = self.handler.drain_events();
        for event in events {
            match event {
                UiEvent::Connected(_) => {
                    self.connected = true;
                    self.status_msg = "Connected".to_string();
                }
                UiEvent::CloseSuccess => {
                    self.connected = false;
                    self.status_msg = "Disconnected".to_string();
                }
                UiEvent::Rgba { display: _ } => {
                    // New frame available — will be rendered in render_remote_screen.
                }
                UiEvent::MessageBox {
                    msgtype: _,
                    title,
                    text,
                    link,
                    retry: _,
                } => {
                    self.msgbox = Some(MsgBox { title, text, link });
                }
                UiEvent::CancelMsgBox { .. } => {
                    self.msgbox = None;
                }
                UiEvent::PeerInfo(info) => {
                    log::info!("Peer info: {}", info.username);
                }
                UiEvent::ConnectionType { secured, direct } => {
                    let kind = if direct { "P2P" } else { "Relay" };
                    let sec = if secured { "Encrypted" } else { "" };
                    self.status_msg = format!("{} {}", kind, sec);
                }
                _ => {}
            }
        }
    }

    fn render_remote_screen(&mut self, ui: &mut Ui) {
        // Try to get the latest RGBA frame from the handler.
        if let Some((rgba_data, w, h)) = self.handler.get_rgba_frame(0) {
            let w = w as u32;
            let h = h as u32;

            if w == 0 || h == 0 {
                return;
            }

            // Validate buffer size: expect w * h * 4 bytes (RGBA).
            let expected = (w * h * 4) as usize;
            if rgba_data.len() < expected {
                return;
            }

            let image =
                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba_data[..expected]);

            match &mut self.screen_texture {
                Some(tex) => {
                    tex.set(image, TextureOptions::LINEAR);
                }
                None => {
                    self.screen_texture = Some(
                        ui.ctx()
                            .load_texture("remote_screen", image, TextureOptions::LINEAR),
                    );
                }
            }

            self.display_w = w;
            self.display_h = h;
            self.handler.consume_rgba(0);
        }

        // Display the texture, scaled to fit the available area while preserving aspect ratio.
        if let Some(tex) = &self.screen_texture {
            let available = ui.available_size();
            let tex_aspect = self.display_w as f32 / self.display_h.max(1) as f32;
            let avail_aspect = available.x / available.y.max(1.0);

            let render_size = if tex_aspect > avail_aspect {
                Vec2::new(available.x, available.x / tex_aspect)
            } else {
                Vec2::new(available.y * tex_aspect, available.y)
            };

            let offset_x = (available.x - render_size.x) / 2.0;
            let offset_y = (available.y - render_size.y) / 2.0;

            ui.add_space(offset_y.max(0.0));
            ui.horizontal(|ui| {
                ui.add_space(offset_x.max(0.0));
                let response = ui.image(egui::load::SizedTexture::new(tex.id(), render_size));
                self.handle_input(ui, &response, render_size);
            });
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.spinner();
                ui.label(
                    RichText::new("Waiting for first frame...")
                        .color(theme::TEXT_SECONDARY),
                );
            });
        }
    }

    /// Map egui input events to remote mouse/keyboard events and send via session.
    fn handle_input(&self, ui: &Ui, response: &egui::Response, render_size: Vec2) {
        if self.display_w == 0 || self.display_h == 0 {
            return;
        }

        let modifiers = ui.input(|i| i.modifiers);
        let alt = modifiers.alt;
        let ctrl = modifiers.ctrl;
        let shift = modifiers.shift;
        let command = modifiers.command;

        // Mouse events.
        if let Some(pos) = response.hover_pos() {
            let rect = response.rect;
            let rel_x = ((pos.x - rect.left()) / render_size.x).clamp(0.0, 1.0);
            let rel_y = ((pos.y - rect.top()) / render_size.y).clamp(0.0, 1.0);

            let remote_x = (rel_x * self.display_w as f32) as i32;
            let remote_y = (rel_y * self.display_h as f32) as i32;

            // Mouse move (mask=0 means just movement).
            let mut mask: i32 = 0;

            // Button clicks: RustDesk uses mask bits for button down/up.
            // 1=left down, 2=left up, 4=right down, 8=right up, 16=mid down, 32=mid up
            // 64=scroll up, 128=scroll down
            if response.clicked() {
                // Left click (down + up).
                self.session.send_mouse(1, remote_x, remote_y, alt, ctrl, shift, command);
                self.session.send_mouse(2, remote_x, remote_y, alt, ctrl, shift, command);
            }
            if response.secondary_clicked() {
                // Right click.
                self.session.send_mouse(4, remote_x, remote_y, alt, ctrl, shift, command);
                self.session.send_mouse(8, remote_x, remote_y, alt, ctrl, shift, command);
            }
            if response.middle_clicked() {
                // Middle click.
                self.session.send_mouse(16, remote_x, remote_y, alt, ctrl, shift, command);
                self.session.send_mouse(32, remote_x, remote_y, alt, ctrl, shift, command);
            }

            // Scroll.
            let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
            if scroll_delta.y.abs() > 0.5 {
                let scroll_mask = if scroll_delta.y > 0.0 { 64 } else { 128 };
                self.session.send_mouse(scroll_mask, remote_x, remote_y, alt, ctrl, shift, command);
            }

            // Mouse move (always send position for cursor tracking).
            if response.hovered() {
                self.session.send_mouse(0, remote_x, remote_y, alt, ctrl, shift, command);
            }
        }
    }
}

impl Drop for SessionView {
    fn drop(&mut self) {
        // Send close signal to terminate the io_loop thread.
        self.session
            .sender
            .write()
            .unwrap()
            .as_ref()
            .map(|s| s.send(Data::Close).ok());
        log::info!("Session dropped for peer: {}", self.peer_id);
    }
}
