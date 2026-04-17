use std::collections::HashMap;
use std::os::raw::c_void;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, RwLock,
};

use hbb_common::{
    log,
    message_proto::{
        CursorData, CursorPosition, DisplayInfo, FileEntry, PeerInfo, ReadEmptyDirsResponse,
        SwitchDisplay, TerminalResponse, WindowsSession,
    },
    rendezvous_proto::ConnType,
};

use crate::client::helper::QualityStatus;
use crate::ui_session_interface::InvokeUiSession;

/// Event types dispatched from the core to the egui UI thread.
#[derive(Debug, Clone)]
pub enum UiEvent {
    Rgba { display: usize },
    PeerInfo(PeerInfo),
    Connected(ConnType),
    ConnectionType { secured: bool, direct: bool },
    MessageBox { msgtype: String, title: String, text: String, link: String, retry: bool },
    CancelMsgBox { tag: String },
    CloseSuccess,
    NewMessage(String),
    JobProgress { id: i32, file_num: i32, speed: f64, finished_size: f64 },
    JobDone { id: i32, file_num: i32 },
    JobError { id: i32, err: String, file_num: i32 },
    VoiceCallStarted,
    VoiceCallClosed(String),
    VoiceCallWaiting,
    VoiceCallIncoming,
    Permission { name: String, value: bool },
    BlockInputState(bool),
    Fingerprint(String),
    RecordStatus(bool),
}

/// Per-display RGBA frame data with a validity flag.
#[derive(Default, Clone)]
struct RgbaData {
    data: Vec<u8>,
    valid: bool,
}

/// The egui-based UI handler that implements `InvokeUiSession`.
///
/// This is the bridge between RustDesk's core (video decode, session management)
/// and the egui rendering loop. It is the pure-Rust replacement for `FlutterHandler`.
#[derive(Clone)]
pub struct EguiHandler {
    /// Per-display RGBA frame buffers: written by decoder thread, read by UI thread.
    display_rgbas: Arc<RwLock<HashMap<usize, RgbaData>>>,
    /// egui context handle — used to call `request_repaint()` when a new frame arrives.
    ctx: Arc<RwLock<Option<egui::Context>>>,
    /// Peer information (displays, platform, version, etc.).
    peer_info: Arc<RwLock<Option<PeerInfo>>>,
    /// Event channel sender for non-frame events.
    event_tx: Arc<RwLock<Option<crossbeam_queue::ArrayQueue<UiEvent>>>>,
    /// Display dimensions: display index -> (x, y, w, h).
    displays: Arc<RwLock<HashMap<usize, (i32, i32, i32, i32)>>>,
    /// Connection status flags.
    connected: Arc<AtomicBool>,
    /// Permissions granted by the remote peer.
    permissions: Arc<RwLock<HashMap<String, bool>>>,
}

impl Default for EguiHandler {
    fn default() -> Self {
        Self {
            display_rgbas: Arc::new(RwLock::new(HashMap::new())),
            ctx: Arc::new(RwLock::new(None)),
            peer_info: Arc::new(RwLock::new(None)),
            event_tx: Arc::new(RwLock::new(Some(crossbeam_queue::ArrayQueue::new(256)))),
            displays: Arc::new(RwLock::new(HashMap::new())),
            connected: Arc::new(AtomicBool::new(false)),
            permissions: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl EguiHandler {
    /// Bind an egui context for repaint requests.
    pub fn set_ctx(&self, ctx: egui::Context) {
        *self.ctx.write().unwrap() = Some(ctx);
    }

    /// Request a repaint from the egui event loop.
    fn request_repaint(&self) {
        if let Some(ctx) = self.ctx.read().unwrap().as_ref() {
            ctx.request_repaint();
        }
    }

    /// Push a UI event to the queue and wake the UI.
    fn push_event(&self, event: UiEvent) {
        if let Some(queue) = self.event_tx.read().unwrap().as_ref() {
            let _ = queue.push(event);
        }
        self.request_repaint();
    }

    /// Drain all pending events from the queue.
    pub fn drain_events(&self) -> Vec<UiEvent> {
        let mut events = Vec::new();
        if let Some(queue) = self.event_tx.read().unwrap().as_ref() {
            while let Some(ev) = queue.pop() {
                events.push(ev);
            }
        }
        events
    }

    /// Get the latest RGBA frame for a display as a slice. Returns None if no valid frame.
    pub fn get_rgba_frame(&self, display: usize) -> Option<(Vec<u8>, i32, i32)> {
        let rgbas = self.display_rgbas.read().unwrap();
        let rgba = rgbas.get(&display)?;
        if !rgba.valid {
            return None;
        }
        let displays = self.displays.read().unwrap();
        let &(_, _, w, h) = displays.get(&display)?;
        Some((rgba.data.clone(), w, h))
    }

    /// Mark a frame as consumed so the decoder can reuse the buffer.
    pub fn consume_rgba(&self, display: usize) {
        if let Some(rgba) = self.display_rgbas.write().unwrap().get_mut(&display) {
            rgba.valid = false;
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn get_peer_info(&self) -> Option<PeerInfo> {
        self.peer_info.read().unwrap().clone()
    }

    pub fn get_permission(&self, name: &str) -> bool {
        self.permissions
            .read()
            .unwrap()
            .get(name)
            .copied()
            .unwrap_or(false)
    }
}

impl InvokeUiSession for EguiHandler {
    fn set_cursor_data(&self, _cd: CursorData) {
        // TODO: custom cursor rendering
    }

    fn set_cursor_id(&self, _id: String) {}

    fn set_cursor_position(&self, _cp: CursorPosition) {}

    fn set_display(&self, x: i32, y: i32, w: i32, h: i32, _cursor_embedded: bool, _scale: f64) {
        // Store the current display dimensions (display 0 for now).
        self.displays.write().unwrap().insert(0, (x, y, w, h));
        self.request_repaint();
    }

    fn switch_display(&self, display: &SwitchDisplay) {
        self.displays.write().unwrap().insert(
            display.display as usize,
            (display.x, display.y, display.width, display.height),
        );
        self.request_repaint();
    }

    fn set_peer_info(&self, peer_info: &PeerInfo) {
        *self.peer_info.write().unwrap() = Some(peer_info.clone());
        self.push_event(UiEvent::PeerInfo(peer_info.clone()));
    }

    fn set_displays(&self, displays: &Vec<DisplayInfo>) {
        let mut map = self.displays.write().unwrap();
        for (i, d) in displays.iter().enumerate() {
            map.insert(i, (d.x, d.y, d.width, d.height));
        }
        self.request_repaint();
    }

    fn set_platform_additions(&self, _data: &str) {}

    fn on_connected(&self, conn_type: ConnType) {
        self.connected.store(true, Ordering::Relaxed);
        self.push_event(UiEvent::Connected(conn_type));
    }

    fn update_privacy_mode(&self) {}

    fn set_permission(&self, name: &str, value: bool) {
        self.permissions
            .write()
            .unwrap()
            .insert(name.to_string(), value);
        self.push_event(UiEvent::Permission {
            name: name.to_string(),
            value,
        });
    }

    fn close_success(&self) {
        self.connected.store(false, Ordering::Relaxed);
        self.push_event(UiEvent::CloseSuccess);
    }

    fn update_quality_status(&self, _qs: QualityStatus) {
        // TODO: expose to UI
    }

    fn set_connection_type(&self, is_secured: bool, direct: bool, _stream_type: &str) {
        self.push_event(UiEvent::ConnectionType {
            secured: is_secured,
            direct,
        });
    }

    fn set_fingerprint(&self, fingerprint: String) {
        self.push_event(UiEvent::Fingerprint(fingerprint));
    }

    fn job_error(&self, id: i32, err: String, file_num: i32) {
        self.push_event(UiEvent::JobError { id, err, file_num });
    }

    fn job_done(&self, id: i32, file_num: i32) {
        self.push_event(UiEvent::JobDone { id, file_num });
    }

    fn clear_all_jobs(&self) {}

    fn new_message(&self, msg: String) {
        self.push_event(UiEvent::NewMessage(msg));
    }

    fn update_transfer_list(&self) {}

    fn load_last_job(&self, _cnt: i32, _job_json: &str, _auto_start: bool) {}

    fn update_folder_files(
        &self,
        _id: i32,
        _entries: &Vec<FileEntry>,
        _path: String,
        _is_local: bool,
        _only_count: bool,
    ) {
    }

    fn confirm_delete_files(&self, _id: i32, _i: i32, _name: String) {}

    fn override_file_confirm(
        &self,
        _id: i32,
        _file_num: i32,
        _to: String,
        _is_upload: bool,
        _is_identical: bool,
    ) {
    }

    fn update_block_input_state(&self, on: bool) {
        self.push_event(UiEvent::BlockInputState(on));
    }

    fn job_progress(&self, id: i32, file_num: i32, speed: f64, finished_size: f64) {
        self.push_event(UiEvent::JobProgress {
            id,
            file_num,
            speed,
            finished_size,
        });
    }

    fn adapt_size(&self) {}

    /// Core RGBA frame handler — called by the decoder thread for each new frame.
    fn on_rgba(&self, display: usize, rgba: &mut scrap::ImageRgb) {
        let mut rgbas = self.display_rgbas.write().unwrap();
        let entry = rgbas.entry(display).or_default();
        // Swap buffers to avoid allocation: give the decoder our old buffer.
        std::mem::swap(&mut rgba.raw, &mut entry.data);
        entry.valid = true;
        drop(rgbas);
        self.push_event(UiEvent::Rgba { display });
    }

    fn msgbox(&self, msgtype: &str, title: &str, text: &str, link: &str, retry: bool) {
        self.push_event(UiEvent::MessageBox {
            msgtype: msgtype.to_string(),
            title: title.to_string(),
            text: text.to_string(),
            link: link.to_string(),
            retry,
        });
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn clipboard(&self, _content: String) {}

    fn cancel_msgbox(&self, tag: &str) {
        self.push_event(UiEvent::CancelMsgBox {
            tag: tag.to_string(),
        });
    }

    fn switch_back(&self, _id: &str) {}

    fn portable_service_running(&self, _running: bool) {}

    fn on_voice_call_started(&self) {
        self.push_event(UiEvent::VoiceCallStarted);
    }

    fn on_voice_call_closed(&self, reason: &str) {
        self.push_event(UiEvent::VoiceCallClosed(reason.to_string()));
    }

    fn on_voice_call_waiting(&self) {
        self.push_event(UiEvent::VoiceCallWaiting);
    }

    fn on_voice_call_incoming(&self) {
        self.push_event(UiEvent::VoiceCallIncoming);
    }

    fn get_rgba(&self, display: usize) -> *const u8 {
        if let Some(rgba) = self.display_rgbas.read().unwrap().get(&display) {
            if rgba.valid {
                return rgba.data.as_ptr();
            }
        }
        std::ptr::null()
    }

    fn next_rgba(&self, display: usize) {
        if let Some(rgba) = self.display_rgbas.write().unwrap().get_mut(&display) {
            rgba.valid = false;
        }
    }

    #[cfg(all(feature = "vram", feature = "flutter"))]
    fn on_texture(&self, _display: usize, _texture: *mut c_void) {}

    fn set_multiple_windows_session(&self, _sessions: Vec<WindowsSession>) {}

    fn set_current_display(&self, _disp_idx: i32) {}

    #[cfg(feature = "flutter")]
    fn is_multi_ui_session(&self) -> bool {
        false
    }

    fn update_record_status(&self, start: bool) {
        self.push_event(UiEvent::RecordStatus(start));
    }

    fn printer_request(&self, _id: i32, _path: String) {}

    fn handle_screenshot_resp(&self, _sid: String, _msg: String) {}

    fn handle_terminal_response(&self, _response: TerminalResponse) {}
}
