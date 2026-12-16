use super::*;
use super::menu::{context_menu_row, menu_popup_style};
use super::theme::{
    network_state_color, network_state_label, terminal_font_family, terminal_theme_for,
    TAB_BAR_HEIGHT,
};

/// 1.0 `.tab-close`: 16x16 transparent button, 10px muted glyph, rounded hover fill.
fn terminal_tab_close_button(ui: &mut egui::Ui, tip: &str) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    let hovered = response.hovered();
    let dark = ui.visuals().dark_mode;
    let muted = ui.visuals().weak_text_color();
    let hover_color = ui.visuals().text_color();
    let hover_bg = if dark {
        egui::Color32::from_rgb(0x44, 0x44, 0x44)
    } else {
        egui::Color32::from_rgb(0xbc, 0xbc, 0xbf)
    };
    if hovered {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(3),
            hover_bg,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "✕",
        egui::FontId::proportional(10.0),
        if hovered { hover_color } else { muted },
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

impl XtShellApp {
    pub(super) fn show_terminal_area(&mut self, ui: &mut egui::Ui, req_tx: &UnboundedSender<UiRequest>) {
        let defaults_font = self.defaults.font_family.clone();
        let defaults_font_size = self.defaults.font_size;
        let defaults_color_scheme = self.defaults.color_scheme.clone();
        let loaded_terminal_fonts = self.loaded_terminal_fonts.clone();
        let mut select_tab: Option<usize> = None;
        let mut close_tab: Option<usize> = None;
        let mut rename_tab: Option<usize> = None;
        let mut clone_tab: Option<usize> = None;
        let ctx = ui.ctx().clone();
        let mut focus_terminal = self.focus_terminal;
        self.focus_terminal = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 2,
                    bottom: 8,
                }),
            )
            .show(ui, |ui| {
            if self.tabs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(tr("⌨\n新建会话 (Ctrl+N)"));
                });
                return;
            }
            // Control the gap below the tab bar explicitly: no item spacing around
            // the header and a compact divider/terminal top padding.
            ui.spacing_mut().item_spacing.y = 0.0;
            let header = ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), TAB_BAR_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    for (index, tab) in self.tabs.iter().enumerate() {
                        let (state_icon, state_color) = if tab.closed {
                            ("✗", egui::Color32::from_rgb(220, 90, 90))
                        } else if tab.connected {
                            ("✓", egui::Color32::from_rgb(80, 170, 100))
                        } else {
                            ("◌", ui.visuals().weak_text_color())
                        };
                        let active = self.active == index;
                        let frame = egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(6, 1))
                            .corner_radius(egui::CornerRadius::same(4))
                            .fill(if active {
                                ui.visuals().selection.bg_fill
                            } else {
                                egui::Color32::TRANSPARENT
                            });
                        frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let state_response = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(state_icon).color(state_color),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if state_response.clicked() {
                                    select_tab = Some(index);
                                }
                                let title_response = ui
                                    .add(egui::Label::new(&tab.title).sense(egui::Sense::click()))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if title_response.clicked() {
                                    select_tab = Some(index);
                                }
                                title_response.context_menu(|ui| {
                                    menu_popup_style(ui);
                                    if context_menu_row(ui, "✏", tr("重命名"), false) {
                                        rename_tab = Some(index);
                                        ui.close();
                                    }
                                    if context_menu_row(ui, "📋", tr("克隆会话"), false) {
                                        clone_tab = Some(index);
                                        ui.close();
                                    }
                                    if context_menu_row(ui, "✖", tr("关闭会话"), false) {
                                        close_tab = Some(index);
                                        ui.close();
                                    }
                                });
                                if terminal_tab_close_button(ui, tr("关闭")) {
                                    close_tab = Some(index);
                                }
                            });
                        });
                        ui.separator();
                    }
                },
            );
            let header_rect = header.response.rect;
            ui.painter().hline(
                header_rect.left()..=header_rect.right(),
                header_rect.bottom(),
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            ui.add_space(2.0);
            let active = self.active.min(self.tabs.len() - 1);
            if let Some(tab) = self.tabs.get_mut(active) {
                let family_value = tab.font_family.as_deref().unwrap_or(&defaults_font);
                let family = terminal_font_family(family_value, &loaded_terminal_fonts);
                let font_size = tab.font_size.unwrap_or(defaults_font_size);
                let font = TerminalFont::new(FontSettings {
                    font_type: egui::FontId::new(font_size as f32, family),
                });
                let scheme = tab
                    .color_scheme
                    .as_deref()
                    .unwrap_or(&defaults_color_scheme);
                let theme = terminal_theme_for(scheme);
                let terminal = TerminalView::new(ui, &mut tab.backend)
                    .set_focus(false)
                    .set_font(font)
                    .set_theme(theme);
                let response = ui.add(terminal);
                let secondary_clicked = response.secondary_clicked();
                if response.clicked() || secondary_clicked || focus_terminal {
                    response.request_focus();
                    focus_terminal = false;
                }
                if secondary_clicked {
                    if let Some(text) = arboard::Clipboard::new()
                        .ok()
                        .and_then(|mut clipboard| clipboard.get_text().ok())
                    {
                        let text = text.replace("\r\n", "\r").replace('\n', "\r");
                        if !text.is_empty() {
                            let _ = req_tx.send(UiRequest::Input {
                                session_id: tab.session_id.clone(),
                                data: text.into_bytes(),
                            });
                        }
                    }
                }
                tab.resize_if_needed(req_tx);
            }
        });
        if let Some(index) = select_tab {
            self.active = index;
            self.focus_terminal = true;
        }
        if let Some(index) = rename_tab {
            if let Some(tab) = self.tabs.get(index) {
                self.tab_rename = Some(TabRenameState {
                    session_id: tab.session_id.clone(),
                    value: tab.title.clone(),
                    focus_pending: true,
                    error: String::new(),
                });
            }
        }
        if let Some(index) = clone_tab {
            self.clone_tab(&ctx, index);
        }
        if let Some(index) = close_tab {
            self.close_tab(index);
        }

        egui::Panel::bottom("poc-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tab) = self.tabs.get(self.active) {
                    let (cols, rows) = tab.backend.size();
                    ui.label(tf("{}x{} | {} 个标签", &[("", (cols).to_string()), ("", (rows).to_string()), ("", (self.tabs.len()).to_string())]));
                    if let Some(network) = &tab.network_status {
                        if !network.forwards.is_empty() {
                            let listening = network
                                .forwards
                                .iter()
                                .filter(|forward| forward.state == NetworkState::Listening)
                                .count();
                            let failed = network
                                .forwards
                                .iter()
                                .filter(|forward| forward.state == NetworkState::Failed)
                                .count();
                            ui.separator();
                            if failed > 0 {
                                ui.colored_label(
                                    network_state_color(NetworkState::Failed),
                                    tf("转发 {listening}/{}（{failed} 失败）", &[("listening", (listening).to_string()), ("", (network.forwards.len()).to_string()), ("failed", (failed).to_string())]),
                                );
                            } else {
                                ui.label(tf("转发 {} 个（{listening} 监听）", &[("", (network.forwards.len()).to_string()), ("listening", (listening).to_string())]));
                            }
                        }
                        if let Some(socks5) = &network.socks5 {
                            ui.separator();
                            ui.colored_label(
                                network_state_color(socks5.state),
                                format!(
                                    "SOCKS5 {} · {}",
                                    socks5.listen,
                                    network_state_label(socks5.state)
                                ),
                            );
                        }
                    }
                } else {
                    ui.label(tr("无活动标签"));
                }
            });
        });
        self.show_tab_rename_dialog(&ctx);
    }
}
