use super::*;
use super::theme::{dialog_button, dialog_footer};
use xtshell_rdp::{RdpConnectOptions, RdpEvent, RdpMouseButton, RdpFrame, RdpSession};

pub(super) struct RdpTab {
    id: String,
    session: RdpSession,
    options: RdpConnectOptions,
    texture: Option<egui::TextureHandle>,
    pending_frame: Option<RdpFrame>,
    desktop_size: (u16, u16),
    connected: bool,
    closed: bool,
    status: Option<String>,
    focused: bool,
    pressed_buttons: [bool; 3],
}

fn rdp_focus_filter() -> egui::EventFilter {
    // The RDP desktop owns Tab, arrow keys and Escape while focused.
    // Without this filter egui treats an arrow press as focus navigation,
    // moving focus out of the RDP surface (e.g. to the toolbar/sidebar)
    // instead of sending the key to the remote session.
    egui::EventFilter {
        tab: true,
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: true,
    }
}

impl RdpTab {
    pub(super) fn connect(
        ctx: &egui::Context,
        handle: &tokio::runtime::Handle,
        id: String,
        options: RdpConnectOptions,
        cert_policy: Option<xtshell_rdp::RdpCertPolicy>,
    ) -> Result<Self, String> {
        let wake_ctx = ctx.clone();
        let session = RdpSession::connect(
            handle,
            options.clone(),
            move || {
                wake_ctx.request_repaint();
            },
            cert_policy,
        )?;
        let desktop_size = (options.width, options.height);
        Ok(Self {
            id,
            session,
            options,
            texture: None,
            pending_frame: None,
            desktop_size,
            connected: false,
            closed: false,
            status: Some(tr("正在连接 RDP…").to_string()),
            focused: false,
            pressed_buttons: [false; 3],
        })
    }

    pub(super) fn options(&self) -> &RdpConnectOptions {
        &self.options
    }

    pub(super) fn desktop_size(&self) -> (u16, u16) {
        self.desktop_size
    }

    pub(super) fn is_connected(&self) -> bool {
        self.connected
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed
    }

    pub(super) fn is_focused(&self) -> bool {
        self.focused
    }

    pub(super) fn status(&self) -> Option<String> {
        self.status.clone()
    }

    pub(super) fn close(&self) {
        self.session.close();
    }

    pub(super) fn suspend(&mut self) {
        if self.focused || self.pressed_buttons.iter().any(|pressed| *pressed) {
            self.session.release_all_input();
            self.focused = false;
            self.pressed_buttons = [false; 3];
        }
    }

    pub(super) fn poll_native_clipboard(&mut self) {
        self.session.poll_native_clipboard();
    }

    pub(super) fn clipboard_poll_interval(&self) -> Option<std::time::Duration> {
        self.session.native_clipboard_poll_interval()
    }

    pub(super) fn poll(&mut self) {
        while let Some(event) = self.session.try_recv_event() {
            match event {
                RdpEvent::Connected => {
                    self.connected = true;
                    self.status = Some(tr("RDP 已连接，等待画面…").to_string());
                    xtshell_core::applog::info("RDP connected");
                }
                RdpEvent::LoginComplete => {
                    xtshell_core::applog::info("RDP login complete");
                }
                RdpEvent::DesktopSize(width, height) => {
                    if width > 0 && height > 0 {
                        self.desktop_size = (width, height);
                    }
                }
                RdpEvent::Closed(message) => {
                    self.connected = false;
                    self.closed = true;
                    self.status = Some(message.clone());
                    xtshell_core::applog::info(&format!("RDP closed: {message}"));
                    self.session.release_all_input();
                }
                RdpEvent::Error(message) => {
                    self.connected = false;
                    self.closed = true;
                    self.status = Some(message.clone());
                    xtshell_core::applog::error(&format!("RDP error: {message}"));
                    self.session.release_all_input();
                }
            }
        }
        if let Some(frame) = self.session.take_latest_frame() {
            self.pending_frame = Some(frame);
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, request_focus: bool) {
        let ctx = ui.ctx().clone();
        if let Some(frame) = self.pending_frame.take() {
            let width = frame.width as usize;
            let height = frame.height as usize;
            if width > 0 && height > 0 && frame.pixels.len() == width * height {
                let pixels: Vec<egui::Color32> = frame
                    .pixels
                    .iter()
                    .map(|pixel| {
                        egui::Color32::from_rgb(
                            ((pixel >> 16) & 0xff) as u8,
                            ((pixel >> 8) & 0xff) as u8,
                            (pixel & 0xff) as u8,
                        )
                    })
                    .collect();
                let image = egui::ColorImage::new([width, height], pixels);
                if let Some(texture) = self.texture.as_mut() {
                    texture.set(image, egui::TextureOptions::LINEAR);
                } else {
                    self.texture = Some(ctx.load_texture(
                        format!("xtshell-rdp-{}", self.id),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                self.desktop_size = (frame.width as u16, frame.height as u16);
                if self.connected {
                    self.status = None;
                }
            }
        }

        let available = ui.available_size();
        let desired = egui::vec2(available.x.max(64.0), available.y.max(64.0));
        let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(8, 10, 14));

        let mut image_rect = rect;
        if let Some(texture) = self.texture.as_ref() {
            let (width, height) = self.desktop_size;
            let width = f32::from(width.max(1));
            let height = f32::from(height.max(1));
            let scale = (rect.width() / width).min(rect.height() / height).max(0.01);
            let size = egui::vec2(width * scale, height * scale);
            image_rect = egui::Rect::from_center_size(rect.center(), size);
            painter.image(
                texture.id(),
                image_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        let show_overlay = self.closed || self.texture.is_none();
        if show_overlay {
            if let Some(status) = self.status.as_deref().filter(|s| !s.is_empty()) {
                painter.text(
                    image_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    status,
                    egui::FontId::proportional(14.0),
                    if self.closed {
                        egui::Color32::from_rgb(255, 150, 120)
                    } else {
                        egui::Color32::from_rgb(210, 215, 225)
                    },
                );
            }
        }

        if request_focus {
            response.request_focus();
        }
        if response.clicked() || response.dragged() {
            response.request_focus();
        }
        let has_focus = response.has_focus();
        if has_focus {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(response.id, rdp_focus_filter());
            });
        }
        if self.focused && !has_focus {
            self.session.release_all_input();
            self.pressed_buttons = [false; 3];
        }
        self.focused = has_focus;
        let accept_keyboard = !self.closed && (has_focus || request_focus);

        let pointer_pos = ui.input(|input| input.pointer.hover_pos());
        if !self.closed && (has_focus || response.hovered() || response.dragged()) {
            if let Some(pos) = pointer_pos {
                if let Some(remote) = map_pointer(pos, image_rect, self.desktop_size) {
                    self.session.mouse_move(remote.0, remote.1);
                }
            }
        }

        let events = ui.input(|input| input.events.clone());
        for event in events {
            match event {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed,
                    ..
                } if accept_keyboard => {
                    let key = physical_key.unwrap_or(key);
                    if let Some((code, extended)) = key_to_scancode(key) {
                        self.session.key_scancode(code, extended, pressed);
                    }
                }
                egui::Event::Text(text) if accept_keyboard => {
                    for ch in text.chars() {
                        if !ch.is_ascii() {
                            self.session.unicode_key(ch, true);
                            self.session.unicode_key(ch, false);
                        }
                    }
                }
                egui::Event::Paste(text) if accept_keyboard => {
                    for ch in text.chars() {
                        self.session.unicode_key(ch, true);
                        self.session.unicode_key(ch, false);
                    }
                }
                egui::Event::Copy if accept_keyboard => {
                    self.session.shortcut_with_ctrl(0x2E);
                }
                egui::Event::Cut if accept_keyboard => {
                    self.session.shortcut_with_ctrl(0x2D);
                }
                egui::Event::PointerMoved(pos)
                    if !self.closed
                        && (response.dragged()
                            || self.pressed_buttons.iter().any(|pressed| *pressed)
                            || image_rect.contains(pos)) =>
                {
                    if let Some(remote) = map_pointer_clamped(pos, image_rect, self.desktop_size) {
                        self.session.mouse_move(remote.0, remote.1);
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } if !self.closed => {
                    let Some(button_index) = mouse_button_index(button) else {
                        continue;
                    };
                    if pressed {
                        if !image_rect.contains(pos) {
                            continue;
                        }
                        if let Some(remote) = map_pointer(pos, image_rect, self.desktop_size) {
                            self.session.mouse_move(remote.0, remote.1);
                        }
                        if let Some(button) = map_mouse_button(button) {
                            self.session.mouse_button(button, pressed);
                            self.pressed_buttons[button_index] = true;
                        }
                    } else if self.pressed_buttons[button_index] {
                        if let Some(remote) = map_pointer_clamped(pos, image_rect, self.desktop_size) {
                            self.session.mouse_move(remote.0, remote.1);
                        }
                        if let Some(button) = map_mouse_button(button) {
                            self.session.mouse_button(button, false);
                        }
                        self.pressed_buttons[button_index] = false;
                    }
                }
                egui::Event::MouseWheel { unit, delta, .. }
                    if !self.closed && response.hovered() =>
                {
                    let scale = match unit {
                        egui::MouseWheelUnit::Line => 100.0,
                        egui::MouseWheelUnit::Page => 1000.0,
                        egui::MouseWheelUnit::Point => 1.0,
                    };
                    if delta.x.abs() > 0.001 {
                        let units = (delta.x * scale).round() as i16;
                        if units != 0 {
                            self.session.wheel(false, units);
                        }
                    }
                    if delta.y.abs() > 0.001 {
                        let units = (delta.y * scale).round() as i16;
                        if units != 0 {
                            self.session.wheel(true, units);
                        }
                    }
                }
                egui::Event::WindowFocused(false) => {
                    self.session.release_all_input();
                    self.pressed_buttons = [false; 3];
                }
                _ => {}
            }
        }
    }
}

fn map_mouse_button(button: egui::PointerButton) -> Option<RdpMouseButton> {
    match button {
        egui::PointerButton::Primary => Some(RdpMouseButton::Left),
        egui::PointerButton::Secondary => Some(RdpMouseButton::Right),
        egui::PointerButton::Middle => Some(RdpMouseButton::Middle),
        _ => None,
    }
}

fn mouse_button_index(button: egui::PointerButton) -> Option<usize> {
    match button {
        egui::PointerButton::Primary => Some(0),
        egui::PointerButton::Secondary => Some(1),
        egui::PointerButton::Middle => Some(2),
        _ => None,
    }
}

fn map_pointer(
    pos: egui::Pos2,
    rect: egui::Rect,
    desktop: (u16, u16),
) -> Option<(u16, u16)> {
    if !rect.contains(pos) || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }
    map_pointer_clamped(pos, rect, desktop)
}

fn map_pointer_clamped(
    pos: egui::Pos2,
    rect: egui::Rect,
    desktop: (u16, u16),
) -> Option<(u16, u16)> {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || desktop.0 == 0 || desktop.1 == 0 {
        return None;
    }
    let nx = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let ny = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
    let max_x = u32::from(desktop.0.saturating_sub(1));
    let max_y = u32::from(desktop.1.saturating_sub(1));
    let x = (nx * max_x as f32).round() as u16;
    let y = (ny * max_y as f32).round() as u16;
    Some((x.min(max_x as u16), y.min(max_y as u16)))
}

/// Maps egui logical keys to PC/AT set-1 scancodes. Returns (code, extended).
fn key_to_scancode(key: egui::Key) -> Option<(u8, bool)> {
    use egui::Key::*;
    Some(match key {
        Escape => (0x01, false),
        Num1 => (0x02, false),
        Num2 => (0x03, false),
        Num3 => (0x04, false),
        Num4 => (0x05, false),
        Num5 => (0x06, false),
        Num6 => (0x07, false),
        Num7 => (0x08, false),
        Num8 => (0x09, false),
        Num9 => (0x0A, false),
        Num0 => (0x0B, false),
        Minus => (0x0C, false),
        Equals | Plus => (0x0D, false),
        Backspace => (0x0E, false),
        Tab => (0x0F, false),
        Q => (0x10, false),
        W => (0x11, false),
        E => (0x12, false),
        R => (0x13, false),
        T => (0x14, false),
        Y => (0x15, false),
        U => (0x16, false),
        I => (0x17, false),
        O => (0x18, false),
        P => (0x19, false),
        OpenBracket | OpenCurlyBracket => (0x1A, false),
        CloseBracket | CloseCurlyBracket => (0x1B, false),
        Enter => (0x1C, false),
        ControlLeft => (0x1D, false),
        ControlRight => (0x1D, true),
        A => (0x1E, false),
        S => (0x1F, false),
        D => (0x20, false),
        F => (0x21, false),
        G => (0x22, false),
        H => (0x23, false),
        J => (0x24, false),
        K => (0x25, false),
        L => (0x26, false),
        Semicolon | Colon => (0x27, false),
        Quote => (0x28, false),
        Backtick => (0x29, false),
        ShiftLeft => (0x2A, false),
        Backslash | Pipe => (0x2B, false),
        Z => (0x2C, false),
        X => (0x2D, false),
        C => (0x2E, false),
        V => (0x2F, false),
        B => (0x30, false),
        N => (0x31, false),
        M => (0x32, false),
        Comma => (0x33, false),
        Period => (0x34, false),
        Slash | Questionmark => (0x35, false),
        ShiftRight => (0x36, false),
        AltLeft => (0x38, false),
        AltRight => (0x38, true),
        Space => (0x39, false),
        CapsLock => (0x3A, false),
        F1 => (0x3B, false),
        F2 => (0x3C, false),
        F3 => (0x3D, false),
        F4 => (0x3E, false),
        F5 => (0x3F, false),
        F6 => (0x40, false),
        F7 => (0x41, false),
        F8 => (0x42, false),
        F9 => (0x43, false),
        F10 => (0x44, false),
        NumLock => (0x45, false),
        ScrollLock => (0x46, false),
        F11 => (0x57, false),
        F12 => (0x58, false),
        F13 => (0x64, false),
        F14 => (0x65, false),
        F15 => (0x66, false),
        F16 => (0x67, false),
        F17 => (0x68, false),
        F18 => (0x69, false),
        F19 => (0x6A, false),
        F20 => (0x6B, false),
        F21 => (0x6C, false),
        F22 => (0x6D, false),
        F23 => (0x6E, false),
        F24 => (0x76, false),
        SuperLeft => {
            if cfg!(target_os = "macos") {
                // macOS Command maps to remote Ctrl, matching mainstream RDP clients.
                (0x1D, false)
            } else {
                (0x5B, true)
            }
        }
        SuperRight => {
            if cfg!(target_os = "macos") {
                (0x1D, true)
            } else {
                (0x5C, true)
            }
        }
        IntlBackslash => (0x56, false),
        PrintScreen => (0x37, true),
        Menu => (0x5D, true),
        Insert => (0x52, true),
        Delete => (0x53, true),
        Home => (0x47, true),
        End => (0x4F, true),
        PageUp => (0x49, true),
        PageDown => (0x51, true),
        ArrowUp => (0x48, true),
        ArrowDown => (0x50, true),
        ArrowLeft => (0x4B, true),
        ArrowRight => (0x4D, true),
        BrowserBack => (0x6A, true),
        BrowserForward => (0x69, true),
        BrowserRefresh => (0x67, true),
        BrowserStop => (0x68, true),
        BrowserSearch => (0x65, true),
        BrowserFavorites => (0x66, true),
        BrowserHome => (0x32, true),
        AudioVolumeMute => (0x20, true),
        AudioVolumeDown => (0x2E, true),
        AudioVolumeUp => (0x30, true),
        MediaTrackNext => (0x19, true),
        MediaTrackPrevious => (0x10, true),
        MediaStop => (0x24, true),
        MediaPlayPause => (0x22, true),
        LaunchMail => (0x6C, true),
        LaunchApp1 => (0x6B, true),
        LaunchApp2 => (0x21, true),
        Exclamationmark => (0x02, false),
        _ => return None,
    })
}

impl XtShellApp {
    pub(super) fn poll_rdp_tabs(&mut self) {
        let mut new_status = None;
        let mut clipboard_poll_ms: Option<u64> = None;
        let active = self.active.min(self.tabs.len().saturating_sub(1));
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            let Some(rdp) = tab.rdp.as_mut() else {
                continue;
            };
            let was_closed = rdp.is_closed();
            rdp.poll();
            rdp.poll_native_clipboard();
            if let Some(interval) = rdp.clipboard_poll_interval() {
                let millis = u64::try_from(interval.as_millis()).unwrap_or(u64::MAX);
                clipboard_poll_ms = Some(clipboard_poll_ms.map_or(millis, |current| current.min(millis)));
            }
            tab.connected = rdp.is_connected();
            tab.closed = rdp.is_closed();
            tab.status = rdp.status();
            if !was_closed && rdp.is_closed() {
                new_status = rdp.status();
            }
            if index != active {
                rdp.suspend();
            }
        }
        if let Some(status) = new_status {
            if !status.is_empty() {
                self.status = status;
            }
        }
        if let Some(millis) = clipboard_poll_ms {
            self.ctx
                .request_repaint_after(std::time::Duration::from_millis(millis.max(1)));
        }
    }

    pub(super) fn rdp_options_from_config(config: &SessionConfig) -> RdpConnectOptions {
        RdpConnectOptions {
            host: config.host.clone().unwrap_or_default(),
            port: config.port.unwrap_or(3389),
            username: config.username.clone().unwrap_or_default(),
            password: config.password.clone().unwrap_or_default(),
            domain: None,
            width: config.rdp_width.unwrap_or(1280),
            height: config.rdp_height.unwrap_or(800),
            clipboard: config.rdp_clipboard,
            drives: config.rdp_drives.clone(),
            printers: config.rdp_printers,
        }
    }

    pub(super) fn open_rdp_tab(
        &mut self,
        ctx: &egui::Context,
        options: RdpConnectOptions,
        title: String,
        profile_id: Option<String>,
    ) {
        let id = format!("rdp-{}", self.next_ui_id);
        self.next_ui_id += 1;
        let wake_ctx = ctx.clone();
        let cert_policy = Some(xtshell_rdp::RdpCertPolicy {
            known_hosts_path: self.core.data_dir().join("rdp_known_hosts"),
            prompt_tx: self.rdp_cert_tx.clone(),
            wake: Arc::new(move || wake_ctx.request_repaint()),
        });
        let rdp = match RdpTab::connect(
            ctx,
            self.rt.handle(),
            id.clone(),
            options,
            cert_policy,
        ) {
            Ok(rdp) => rdp,
            Err(err) => {
                self.status = tf("启动档案失败: {err}", &[("err", err)]);
                return;
            }
        };
        let mut tab = self.new_tab(ctx, id, title, "rdp");
        tab.rdp = Some(rdp);
        tab.profile_id = profile_id;
        self.tabs.push(tab);
        self.active = self.tabs.len().saturating_sub(1);
        self.focus_terminal = true;
        self.status.clear();
    }

    pub(super) fn poll_rdp_cert_prompts(&mut self) {
        while let Ok(prompt) = self.rdp_cert_rx.try_recv() {
            self.rdp_cert_prompts.push(prompt);
        }
    }

    pub(super) fn show_rdp_cert_prompt(&mut self, ctx: &egui::Context) {
        if self.rdp_cert_active.is_none() && !self.rdp_cert_prompts.is_empty() {
            self.rdp_cert_active = Some(self.rdp_cert_prompts.remove(0));
        }
        let Some(prompt) = self.rdp_cert_active.as_ref() else {
            return;
        };
        let mut open = true;
        let mut decision: Option<bool> = None;
        egui::Window::new(tr("确认 RDP 服务器证书"))
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(false)
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(tf(
                    "连接到 {endpoint} 时服务器证书校验失败。",
                    &[("endpoint", prompt.endpoint.clone())],
                ));
                ui.label(tr("校验错误："));
                ui.monospace(&prompt.reason);
                ui.add_space(6.0);
                ui.label(tr("证书 SHA-256 指纹："));
                ui.add(egui::Label::new(egui::RichText::new(&prompt.fingerprint).monospace()).wrap());
                ui.colored_label(
                    egui::Color32::from_rgb(255, 170, 80),
                    tr("仅当你确认这是目标服务器时才接受。接受后将保存该指纹，下次连接不再提示。"),
                );
                dialog_footer(ui, |ui| {
                    if dialog_button(ui, tr("接受并继续"), true, true).clicked() {
                        decision = Some(true);
                    }
                    if dialog_button(ui, tr("拒绝"), false, true).clicked() {
                        decision = Some(false);
                    }
                });
            });
        if !open && decision.is_none() {
            decision = Some(false);
        }
        if let Some(accept) = decision {
            if let Some(prompt) = self.rdp_cert_active.take() {
                let _ = prompt.reply.send(accept);
            }
            log::info!("RDP certificate decision accept={accept}");
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod focus_filter_tests {
    use super::*;

    fn focus_after_right_arrow(lock: bool) -> (egui::Id, egui::Id, Option<egui::Id>) {
        let ctx = egui::Context::default();
        let mut first = None;
        let mut second = None;
        for frame in 0..3 {
            let events = if frame == 2 {
                vec![egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key: Some(egui::Key::ArrowRight),
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }]
            } else {
                Vec::new()
            };
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(raw, |ui| {
                ui.horizontal(|ui| {
                    let a = ui.button("first");
                    let b = ui.button("second");
                    if first.is_none() {
                        a.request_focus();
                        first = Some(a.id);
                        second = Some(b.id);
                    }
                    if lock && ui.memory(|memory| memory.has_focus(a.id)) {
                        ui.memory_mut(|memory| {
                            memory.set_focus_lock_filter(a.id, rdp_focus_filter());
                        });
                    }
                });
            });
            output.textures_delta.clear();
        }
        (first.unwrap(), second.unwrap(), ctx.memory(|memory| memory.focused()))
    }

    #[test]
    fn right_arrow_does_not_move_focus_out_of_rdp() {
        let (_first, second, unlocked_focus) = focus_after_right_arrow(false);
        assert_eq!(unlocked_focus, Some(second), "arrow key should navigate when unlocked");

        let (first, _second, locked_focus) = focus_after_right_arrow(true);
        assert_eq!(
            locked_focus,
            Some(first),
            "RDP must keep focus so the arrow key reaches the remote desktop"
        );
    }
}
