use super::*;

impl XtShellApp {
    pub(super) fn save_settings(&self) {
        let settings = AppSettings {
            theme: self.app_theme.clone(),
            language: self.language.code().to_string(),
            font_family: self.defaults.font_family.clone(),
            font_size: self.defaults.font_size,
            encoding: self.defaults.encoding.clone(),
            color_scheme: self.defaults.color_scheme.clone(),
            local_shell: self.defaults.local_shell.clone(),
            local_shell_args: self.defaults.local_shell_args.clone(),
            show_terminal_scrollbar: self.defaults.show_terminal_scrollbar,
        };
        settings.save(&self.core.data_dir);
    }

    pub(super) fn apply_font_dialog(&mut self, font_family: &str, font_size: u16) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err(tr("没有活动会话").to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.font_family = Some(font_family.to_string());
            tab.font_size = Some(font_size);
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            self.update_profile(&profile_id, |req| {
                let mut appearance = req.terminal_appearance.clone().unwrap_or_default();
                appearance.font_family = Some(font_family.to_string());
                appearance.font_size = Some(font_size);
                req.terminal_appearance = Some(appearance);
            })?;
        }
        Ok(())
    }

    pub(super) fn apply_encoding_dialog(&mut self, encoding: &str) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err(tr("没有活动会话").to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.set_encoding(encoding);
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            let value = if encoding == "utf-8" {
                None
            } else {
                Some(encoding.to_string())
            };
            self.update_profile(&profile_id, |req| {
                req.encoding = value;
            })?;
        }
        Ok(())
    }

    pub(super) fn apply_appearance_dialog(&mut self, color_scheme: &str) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err(tr("没有活动会话").to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.color_scheme = Some(color_scheme.to_string());
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            self.update_profile(&profile_id, |req| {
                let mut appearance = req.terminal_appearance.clone().unwrap_or_default();
                appearance.color_scheme = Some(color_scheme.to_string());
                req.terminal_appearance = Some(appearance);
            })?;
        }
        Ok(())
    }

    pub(super) fn apply_defaults_dialog(&mut self, dialog: &DefaultsDialogState) -> Result<(), String> {
        let font_size = dialog
            .font_size
            .trim()
            .parse::<u16>()
            .unwrap_or(13)
            .clamp(8, 32);
        let shell = dialog.local_shell.trim().to_string();
        let shell_args = if shell.is_empty() {
            String::new()
        } else {
            dialog.local_shell_args.trim().to_string()
        };
        self.defaults = TerminalDefaults {
            font_family: dialog.font_family.clone(),
            font_size,
            encoding: dialog.encoding.clone(),
            color_scheme: dialog.color_scheme.clone(),
            local_shell: shell,
            local_shell_args: shell_args,
            show_terminal_scrollbar: dialog.show_terminal_scrollbar,
        };
        let encoding = self.defaults.encoding.clone();
        if let Some(index) = self.active_tab_index() {
            let profile_id = {
                let tab = &mut self.tabs[index];
                tab.set_encoding(&encoding);
                tab.profile_id.clone()
            };
            if let Some(profile_id) = profile_id {
                let appearance = TerminalAppearance {
                    font_family: Some(self.defaults.font_family.clone()),
                    font_size: Some(self.defaults.font_size),
                    encoding: Some(self.defaults.encoding.clone()),
                    color_scheme: Some(self.defaults.color_scheme.clone()),
                };
                self.update_profile(&profile_id, |req| {
                    req.terminal_appearance = Some(appearance);
                })?;
            }
        }
        self.save_settings();
        Ok(())
    }
}
