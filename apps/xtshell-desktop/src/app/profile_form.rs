use super::*;
use super::theme::{
    dialog_button, dialog_compact_button, dialog_footer, dialog_small_button,
    dialog_square_button,
};

impl XtShellApp {
    pub(super) fn show_profile_form(&mut self, ctx: &egui::Context) {
        if let Some(mut form) = self.profile_form.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let title = if form.id.is_some() {
                tr("编辑会话")
            } else if form.connect {
                tr("新建会话")
            } else {
                tr("新建档案")
            };
            egui::Window::new(title)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(true)
                .default_width(560.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (key, label, enabled) in [
                            ("general", tr("常规"), true),
                            ("terminal", tr("终端"), true),
                            ("forward", tr("转发"), form.protocol == "ssh"),
                        ] {
                            ui.add_enabled_ui(enabled, |ui| {
                                if ui.selectable_label(form.active_tab == key, label).clicked() {
                                    form.active_tab = key.to_string();
                                }
                            });
                        }
                    });
                    ui.separator();
                    match form.active_tab.as_str() {
                        "terminal" => {
                            egui::Grid::new("profile-terminal-grid")
                                .num_columns(2)
                                .spacing([12.0, 12.0])
                                .show(ui, |ui| {
                                    ui.label(tr("编码"));
                                    egui::ComboBox::from_id_salt("profile-encoding")
                                        .selected_text(option_label(
                                            ENCODING_OPTIONS.as_slice(),
                                            &form.encoding,
                                        ))
                                        .width(140.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in ENCODING_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.encoding,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label(tr("字体"));
                                    egui::ComboBox::from_id_salt("profile-font")
                                        .selected_text(option_label(
                                            FONT_OPTIONS.as_slice(),
                                            &form.font_family,
                                        ))
                                        .width(280.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in FONT_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.font_family,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label(tr("字号"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.font_size)
                                            .desired_width(80.0),
                                    );
                                    ui.end_row();
                                    ui.label(tr("配色"));
                                    egui::ComboBox::from_id_salt("profile-color")
                                        .selected_text(option_label(
                                            COLOR_SCHEME_OPTIONS.as_slice(),
                                            &form.color_scheme,
                                        ))
                                        .width(170.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in COLOR_SCHEME_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.color_scheme,
                                                    value.to_string(),
                                                    tr(label),
                                                );
                                            }
                                        });
                                    ui.end_row();
                                });
                            ui.label(tr("以上设置仅对本会话生效，未修改时沿用全局设置。"));
                        }
                        "forward" if form.protocol == "ssh" => {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut form.socks5_enabled, tr("SOCKS5 代理"));
                                ui.label("127.0.0.1");
                                ui.label(":");
                                ui.add_enabled(
                                    form.socks5_enabled,
                                    egui::TextEdit::singleline(&mut form.socks5_port)
                                        .desired_width(70.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut form.x11_forwarding, tr("X11 转发"));
                            });
                            ui.label(tr("勾选后允许远端 X11 程序将窗口转发到本机（需要本机运行 X Server 并设置 DISPLAY）。"));
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.strong(tr("本地端口转发"));
                                if dialog_small_button(ui, tr("+ 添加")).clicked() {
                                    form.forwards.push(ForwardForm {
                                        local_addr: String::new(),
                                        local_port: String::new(),
                                        remote_addr: String::new(),
                                        remote_port: String::new(),
                                    });
                                }
                            });
                            if form.forwards.is_empty() {
                                ui.label(
                                    tr("暂无转发规则。添加后连接时会在本地监听，并经本会话转发到远端。"),
                                );
                            } else {
                                let mut remove: Option<usize> = None;
                                egui::Grid::new("profile-forward-grid")
                                    .num_columns(5)
                                    .spacing([10.0, 8.0])
                                    .show(ui, |ui| {
                                        ui.label(tr("本地地址"));
                                        ui.label(tr("本地端口"));
                                        ui.label(tr("远端地址"));
                                        ui.label(tr("远端端口"));
                                        ui.label("");
                                        ui.end_row();
                                        for (index, forward) in form.forwards.iter_mut().enumerate() {
                                            ui.add_sized(
                                                egui::vec2(160.0, 24.0),
                                                egui::TextEdit::singleline(&mut forward.local_addr)
                                                    .hint_text("127.0.0.1"),
                                            );
                                            ui.add_sized(
                                                egui::vec2(60.0, 24.0),
                                                egui::TextEdit::singleline(&mut forward.local_port),
                                            );
                                            ui.add_sized(
                                                egui::vec2(160.0, 24.0),
                                                egui::TextEdit::singleline(&mut forward.remote_addr)
                                                    .hint_text("127.0.0.1"),
                                            );
                                            ui.add_sized(
                                                egui::vec2(60.0, 24.0),
                                                egui::TextEdit::singleline(&mut forward.remote_port),
                                            );
                                            if dialog_square_button(ui, "✕")
                                                .on_hover_text(tr("删除"))
                                                .clicked()
                                            {
                                                remove = Some(index);
                                            }
                                            ui.end_row();
                                        }
                                    });
                                if let Some(index) = remove {
                                    form.forwards.remove(index);
                                }
                            }
                            ui.label(
                                tr("例：本地 127.0.0.1:8080 → 远端 127.0.0.1:80，本机访问 127.0.0.1:8080 即等价于在服务器上访问 80 端口。"),
                            );
                        }
                        _ => {
                            egui::Grid::new("profile-general-grid")
                                .num_columns(2)
                                .spacing([12.0, 12.0])
                                .show(ui, |ui| {
                                    ui.label(tr("协议"));
                                    egui::ComboBox::from_id_salt("profile-protocol")
                                        .selected_text(match form.protocol.as_str() {
                                            "ssh" => "SSH",
                                            "telnet" => "Telnet",
                                            "serial" => "Serial",
                                            "local" => "Local",
                                            "rdp" => "RDP",
                                            other => other,
                                        })
                                        .width(160.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in [
                                                ("ssh", "SSH"),
                                                ("telnet", "Telnet"),
                                                ("serial", "Serial"),
                                                ("local", "Local"),
                                                ("rdp", "RDP"),
                                            ] {
                                                let old_default = match form.protocol.as_str() {
                                                    "ssh" => "22",
                                                    "telnet" => "23",
                                                    "rdp" => "3389",
                                                    _ => "",
                                                };
                                                let new_default = match value {
                                                    "ssh" => "22",
                                                    "telnet" => "23",
                                                    "rdp" => "3389",
                                                    _ => "",
                                                };
                                                let old_port = form.port.trim().to_string();
                                                let response = ui.selectable_value(
                                                    &mut form.protocol,
                                                    value.to_string(),
                                                    label,
                                                );
                                                if response.changed()
                                                    && (old_port.is_empty()
                                                        || old_port == old_default)
                                                {
                                                    form.port = new_default.to_string();
                                                }
                                            }
                                        });
                                    ui.end_row();
                                    match form.protocol.as_str() {
                                        "ssh" | "telnet" | "rdp" => {
                                            ui.label(tr("主机"));
                                            ui.add(
                                                egui::TextEdit::singleline(&mut form.host)
                                                    .hint_text("example.com"),
                                            );
                                            ui.end_row();
                                            ui.label(tr("端口"));
                                            ui.add(
                                                egui::TextEdit::singleline(&mut form.port)
                                                    .desired_width(80.0),
                                            );
                                            ui.end_row();
                                            if form.protocol == "telnet" || form.protocol == "rdp" {
                                                ui.label(if form.protocol == "rdp" { tr("用户名") } else { tr("账号") });
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.username)
                                                        .hint_text(if form.protocol == "rdp" {
                                                            "Administrator / DOMAIN\\user"
                                                        } else {
                                                            "root"
                                                        }),
                                                );
                                                ui.end_row();
                                                ui.label(tr("密码"));
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut form.password,
                                                    )
                                                    .password(true),
                                                );
                                                ui.end_row();
                                                if form.protocol == "rdp" {
                                                    ui.label(tr("分辨率"));
                                                    egui::ComboBox::from_id_salt("profile-rdp-resolution")
                                                        .selected_text(form.rdp_resolution.as_str())
                                                        .width(140.0)
                                                        .show_ui(ui, |ui| {
                                                            let current = form.rdp_resolution.clone();
                                                            for option in RDP_RESOLUTIONS {
                                                                ui.selectable_value(
                                                                    &mut form.rdp_resolution,
                                                                    (*option).to_string(),
                                                                    *option,
                                                                );
                                                            }
                                                            if !RDP_RESOLUTIONS.contains(&current.as_str()) {
                                                                ui.selectable_value(
                                                                    &mut form.rdp_resolution,
                                                                    current.clone(),
                                                                    &current,
                                                                );
                                                            }
                                                        });
                                                    ui.end_row();
                                                    ui.label(tr("剪贴板"));
                                                    ui.horizontal(|ui| {
                                                        ui.checkbox(
                                                            &mut form.rdp_clipboard,
                                                            tr("启用剪贴板重定向（含文件传输）"),
                                                        );
                                                        if cfg!(target_os = "linux") {
                                                            ui.weak(tr("Linux 暂不支持文件传输"));
                                                        }
                                                    });
                                                    ui.end_row();
                                                    ui.label(tr("打印机"));
                                                    ui.checkbox(
                                                        &mut form.rdp_printers,
                                                        tr("重定向默认打印机"),
                                                    );
                                                    ui.end_row();
                                                    ui.label(tr("磁盘"));
                                                    ui.vertical(|ui| {
                                                        ui.checkbox(
                                                            &mut form.rdp_drives_enabled,
                                                            tr("重定向本机目录"),
                                                        );
                                                        if form.rdp_drives_enabled {
                                                            let mut remove = None;
                                                            for (index, path) in
                                                                form.rdp_drives.iter().enumerate()
                                                            {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(path.as_str());
                                                                    if dialog_square_button(ui, "✕")
                                                                        .on_hover_text(tr("移除"))
                                                                        .clicked()
                                                                    {
                                                                        remove = Some(index);
                                                                    }
                                                                });
                                                            }
                                                            if let Some(index) = remove {
                                                                form.rdp_drives.remove(index);
                                                            }
                                                            if dialog_compact_button(
                                                                ui,
                                                                tr("添加目录…"),
                                                                true,
                                                            )
                                                            .clicked()
                                                            {
                                                                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                                                    let value =
                                                                        path.to_string_lossy().into_owned();
                                                                    if !form
                                                                        .rdp_drives
                                                                        .iter()
                                                                        .any(|existing| existing == &value)
                                                                    {
                                                                        form.rdp_drives.push(value);
                                                                    }
                                                                }
                                                            }
                                                            if !cfg!(windows) {
                                                                ui.weak(tr(
                                                                    "非 Windows 平台当前仅使用第一个目录作为共享目录",
                                                                ));
                                                            }
                                                        }
                                                    });
                                                    ui.end_row();
                                                }
                                            } else {
                                                ui.label(tr("用户名"));
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.username)
                                                        .hint_text("root"),
                                                );
                                                ui.end_row();
                                                ui.label(tr("认证方式"));
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .selectable_label(
                                                            form.auth_mode == "password",
                                                            tr("密码"),
                                                        )
                                                        .clicked()
                                                    {
                                                        form.auth_mode =
                                                            "password".to_string();
                                                    }
                                                    if ui
                                                        .selectable_label(
                                                            form.auth_mode == "key",
                                                            tr("私钥"),
                                                        )
                                                        .clicked()
                                                    {
                                                        form.auth_mode = "key".to_string();
                                                    }
                                                });
                                                ui.end_row();
                                                if form.auth_mode == "key" {
                                                    ui.label(tr("私钥路径"));
                                                    ui.horizontal(|ui| {
                                                        let input_response = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut form.private_key,
                                                            )
                                                            .hint_text(
                                                                "C:\\Users\\you\\.ssh\\id_rsa",
                                                            )
                                                            .desired_width(280.0),
                                                        );
                                                        // Keep the browse button exactly as tall as the key input.
                                                        let input_height =
                                                            input_response.rect.height();
                                                        let browse_response = ui
                                                            .scope(|ui| {
                                                                ui.spacing_mut().button_padding =
                                                                    egui::vec2(12.0, 4.0);
                                                                ui.add_enabled(
                                                                    true,
                                                                    egui::Button::new(
                                                                        egui::RichText::new("…")
                                                                            .size(11.0),
                                                                    )
                                                                    .min_size(egui::vec2(
                                                                        0.0,
                                                                        input_height,
                                                                    ))
                                                                    .corner_radius(
                                                                        egui::CornerRadius::same(4),
                                                                    ),
                                                                )
                                                            })
                                                            .inner;
                                                        if browse_response
                                                            .on_hover_text(tr("选择私钥文件"))
                                                            .clicked()
                                                        {
                                                            if let Some(path) = rfd::FileDialog::new()
                                                                .set_title(tr("选择私钥文件"))
                                                                .pick_file()
                                                            {
                                                                form.private_key = path
                                                                    .to_string_lossy()
                                                                    .into_owned();
                                                            }
                                                        }
                                                    });
                                                    ui.end_row();
                                                    ui.label(tr("私钥口令"));
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut form.passphrase,
                                                        )
                                                        .password(true),
                                                    );
                                                    ui.end_row();
                                                } else {
                                                    ui.label(tr("密码"));
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut form.password,
                                                        )
                                                        .password(true),
                                                    );
                                                    ui.end_row();
                                                }
                                            }
                                        }
                                        "serial" => {
                                            if !form.serial_ports_loaded {
                                                form.refresh_serial_ports();
                                            }
                                            ui.label(tr("串口"));
                                            ui.horizontal(|ui| {
                                                let ports = form.serial_ports.clone();
                                                let selected = if form.serial_port.is_empty() {
                                                    tr("未检测到串口").to_string()
                                                } else if let Some((_, kind)) = ports
                                                    .iter()
                                                    .find(|(path, _)| path == &form.serial_port)
                                                {
                                                    format!("{}（{}）", form.serial_port, kind)
                                                } else {
                                                    form.serial_port.clone()
                                                };
                                                egui::ComboBox::from_id_salt(
                                                    "profile-serial-port",
                                                )
                                                .selected_text(selected)
                                                .width(220.0)
                                                .show_ui(ui, |ui| {
                                                    if ports.is_empty() {
                                                        ui.label(tr("未检测到串口"));
                                                    }
                                                    for (path, kind) in &ports {
                                                        ui.selectable_value(
                                                            &mut form.serial_port,
                                                            path.clone(),
                                                            format!("{path}（{kind}）"),
                                                        );
                                                    }
                                                });
                                                if ui
                                                    .small_button("⟳")
                                                    .on_hover_text(tr("重新查询串口"))
                                                    .clicked()
                                                {
                                                    form.serial_ports_loaded = false;
                                                }
                                            });
                                            ui.end_row();
                                            ui.label(tr("波特率"));
                                            let baud = form
                                                .baud_rate
                                                .trim()
                                                .parse::<u32>()
                                                .unwrap_or(9600);
                                            egui::ComboBox::from_id_salt("profile-baud")
                                                .selected_text(baud.to_string())
                                                .width(120.0)
                                                .show_ui(ui, |ui| {
                                                    for value in BAUD_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.baud_rate,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                    if !BAUD_OPTIONS.contains(&baud) {
                                                        ui.selectable_value(
                                                            &mut form.baud_rate,
                                                            baud.to_string(),
                                                            baud.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label(tr("数据位"));
                                            let data_bits = form
                                                .data_bits
                                                .trim()
                                                .parse::<u8>()
                                                .unwrap_or(8);
                                            egui::ComboBox::from_id_salt("profile-data-bits")
                                                .selected_text(data_bits.to_string())
                                                .width(100.0)
                                                .show_ui(ui, |ui| {
                                                    for value in DATA_BITS_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.data_bits,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label(tr("停止位"));
                                            let stop_bits = form
                                                .stop_bits
                                                .trim()
                                                .parse::<u8>()
                                                .unwrap_or(1);
                                            egui::ComboBox::from_id_salt("profile-stop-bits")
                                                .selected_text(stop_bits.to_string())
                                                .width(100.0)
                                                .show_ui(ui, |ui| {
                                                    for value in STOP_BITS_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.stop_bits,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label(tr("校验位"));
                                            egui::ComboBox::from_id_salt("profile-parity")
                                                .selected_text(form.parity.clone())
                                                .width(180.0)
                                                .show_ui(ui, |ui| {
                                                    for (value, label, enabled) in PARITY_OPTIONS
                                                    {
                                                        ui.add_enabled_ui(enabled, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    form.parity == value,
                                                                    tr(label),
                                                                )
                                                                .clicked()
                                                            {
                                                                form.parity =
                                                                    value.to_string();
                                                            }
                                                        });
                                                    }
                                                });
                                            ui.end_row();
                                        }
                                        "local" => {
                                            ui.label("Shell");
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.shell)
                                                        .hint_text(
                                                            tr("留空使用系统默认（cmd.exe / $SHELL）"),
                                                        ),
                                                );
                                                if dialog_compact_button(ui, tr("浏览…"), true)
                                                    .on_hover_text(tr("选择 Shell 程序"))
                                                    .clicked()
                                                {
                                                    if let Some(path) =
                                                        rfd::FileDialog::new().pick_file()
                                                    {
                                                        form.shell = path
                                                            .to_string_lossy()
                                                            .into_owned();
                                                    }
                                                }
                                                if dialog_compact_button(ui, tr("清除"), true)
                                                    .on_hover_text(tr("清除，使用系统默认"))
                                                    .clicked()
                                                {
                                                    form.shell.clear();
                                                }
                                            });
                                            ui.end_row();
                                            ui.label(tr("参数"));
                                            let args_enabled =
                                                !form.shell.trim().is_empty();
                                            ui.add_enabled(
                                                args_enabled,
                                                egui::TextEdit::singleline(
                                                    &mut form.shell_args,
                                                )
                                                .hint_text(tr("如 -NoLogo")),
                                            );
                                            ui.end_row();
                                        }
                                        _ => {}
                                    }
                                    let name_placeholder = if form.protocol == "local" {
                                        tr("自动使用 Shell 名").to_string()
                                    } else if form.protocol == "serial" {
                                        tr("自动使用串口名").to_string()
                                    } else if form.host.trim().is_empty() {
                                        tr("自动使用主机名").to_string()
                                    } else {
                                        form.host.trim().to_string()
                                    };
                                    ui.label(tr("会话名称"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.name)
                                            .hint_text(name_placeholder),
                                    );
                                    ui.end_row();
                                    if form.protocol == "ssh" || form.protocol == "telnet" || form.protocol == "rdp" {
                                        let remember_label =
                                            if form.id.is_some() && form.has_stored_password {
                                                tr("已记住密码（留空密码框则保留原密码）")
                                            } else if form.protocol == "rdp" {
                                                tr("加密保存密码（默认不记住）")
                                            } else {
                                                tr("加密保存密码/私钥口令（默认不记住）")
                                            };
                                        ui.label(tr("记住密码"));
                                        ui.checkbox(&mut form.remember_password, remember_label);
                                        ui.end_row();
                                    }
                                });
                        }
                    }
                    if !form.error.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 120, 120), &form.error);
                    }
                    let submit_label = if form.connect { tr("连接") } else { tr("保存") };
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, submit_label, true, true).clicked() {
                            save = true;
                        }
                        if dialog_button(ui, tr("取消"), false, true).clicked() {
                            cancel = true;
                        }
                    });
                });
            if save {
                if form.connect {
                    self.submit_connect_form(ctx, form);
                } else {
                    self.save_profile_form(form);
                }
            } else if open && !cancel {
                self.profile_form = Some(form);
            }
        }
    }
}
