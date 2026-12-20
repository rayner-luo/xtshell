use std::sync::Arc;

use tauri::State;

use serde::Serialize;

#[cfg(target_os = "linux")]
use gtk::prelude::ObjectExt;

use xtshell_core::applog;
use xtshell_core::error::ApiError;
use xtshell_core::profile::{ProfilesTree, SaveProfileRequest, SharedProfiles, TerminalAppearance};
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::session::manager::{SessionConfig, SessionId, SessionInfo, SharedManager};
use xtshell_core::sftp::SftpEntryDto;

/// 主题切换同步到原生层：Linux 上 select 下拉/右键菜单等由 GTK 原生渲染，
/// 运行时切换 GtkSettings 主题使其跟随应用主题；其他平台由网页层 color-scheme 自管。
/// 注意：不能用 gtk-application-prefer-dark-theme——webview 存在后 false→true
/// 切换会导致 WebKitGTK 的下拉弹出窗口无法创建（实测），改设完整主题名则无此问题。
#[tauri::command]
pub fn set_native_theme(dark: bool) {
    #[cfg(target_os = "linux")]
    if let Some(settings) = gtk::Settings::default() {
        settings.set_property(
            "gtk-theme-name",
            if dark { "Adwaita-dark" } else { "Adwaita" },
        );
    }
    #[cfg(not(target_os = "linux"))]
    let _ = dark;
}

/// 应用日志（启动日志）：返回日志文件路径与最近若干行，**最新在最前**。
#[derive(Debug, Serialize)]
pub struct AppLogDto {
    pub path: String,
    pub lines: Vec<String>,
}

#[tauri::command]
pub fn read_app_log(limit: Option<usize>) -> AppLogDto {
    AppLogDto {
        path: applog::path()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        lines: applog::tail(limit.unwrap_or(2000)),
    }
}

#[tauri::command]
pub fn clear_app_log() {
    applog::clear();
}

#[tauri::command]
pub fn list_serial_ports() -> Result<Vec<xtshell_core::protocol::serial::SerialPortInfo>, ApiError> {
    xtshell_core::protocol::serial::available_ports().map_err(ApiError::from)
}

#[tauri::command]
pub async fn create_session(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    config: SessionConfig,
) -> Result<SessionId, ApiError> {
    Ok(xtshell_core::connector::create_session(
        (*runtime).clone(),
        (*mgr).clone(),
        config,
    )
    .await)
}

#[tauri::command]
pub async fn close_session(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    id: SessionId,
) -> Result<(), ApiError> {
    // 锁内只做同步移除；stream.close() 在锁外 await（可能涉及网络往返）
    let stream = mgr
        .lock()
        .await
        .take_for_close(&id)
        .map_err(ApiError::from)?;
    runtime.host_key_gate.cancel(&id);
    if let Some(stream) = stream {
        stream.lock().await.close().await.map_err(ApiError::from)?;
    }
    runtime.events.sessions_changed();
    Ok(())
}

#[tauri::command]
pub async fn list_sessions(mgr: State<'_, SharedManager>) -> Result<Vec<SessionInfo>, ApiError> {
    Ok(mgr.lock().await.list())
}

/// 首次连接 SSH 主机时由前端投递确认结果（接受后写入 known_hosts）。
#[tauri::command]
pub fn ssh_hostkey_decision(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: String,
    accept: bool,
) {
    runtime.host_key_gate.resolve(&id, accept);
}

#[tauri::command]
pub async fn send_input(
    mgr: State<'_, SharedManager>,
    id: SessionId,
    data: String,
) -> Result<(), ApiError> {
    // 输入指令缓存（sz/rz 方向 hint），再直写流
    xtshell_core::zmodem::note_input(&id, &data);
    xtshell_core::session::manager::send_input_shared(mgr.inner(), &id, data.as_bytes())
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn resize_session(
    mgr: State<'_, SharedManager>,
    id: SessionId,
    cols: u32,
    rows: u32,
) -> Result<(), ApiError> {
    xtshell_core::session::manager::resize_shared(mgr.inner(), &id, cols, rows)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn get_session_output(
    mgr: State<'_, SharedManager>,
    id: SessionId,
    offset: u64,
) -> Result<(Vec<u8>, u64), ApiError> {
    mgr.lock()
        .await
        .get_output(&id, offset)
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn reconnect_session(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    id: SessionId,
) -> Result<SessionId, ApiError> {
    let config = mgr.lock().await.take_closed(&id).map_err(ApiError::from)?;
    Ok(xtshell_core::connector::create_session(
        (*runtime).clone(),
        (*mgr).clone(),
        config,
    )
    .await)
}

#[tauri::command]
pub async fn set_session_log(
    mgr: State<'_, SharedManager>,
    id: SessionId,
    path: Option<String>,
) -> Result<Option<String>, ApiError> {
    let mut guard = mgr.lock().await;
    match path {
        Some(path) => {
            // 文件名由前端在「另存为」里指定（默认 `年月日时分秒.txt`）
            let saved = guard.start_log(&id, &path).map_err(ApiError::from)?;
            Ok(Some(saved))
        }
        None => {
            guard.stop_log(&id).map_err(ApiError::from)?;
            Ok(None)
        }
    }
}

#[tauri::command]
pub async fn list_profiles(profiles: State<'_, SharedProfiles>) -> Result<ProfilesTree, ApiError> {
    Ok(profiles.lock().await.tree())
}

#[tauri::command]
pub async fn save_profile(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    req: SaveProfileRequest,
) -> Result<String, ApiError> {
    let id = profiles.lock().await.upsert_session(req).map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(id)
}

#[tauri::command]
pub async fn update_profile_appearance(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
    appearance: TerminalAppearance,
) -> Result<(), ApiError> {
    profiles
        .lock()
        .await
        .set_terminal_appearance(&id, appearance)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn delete_profile(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
) -> Result<(), ApiError> {
    profiles.lock().await.delete_session(&id).map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn launch_profile(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    mgr: State<'_, SharedManager>,
    id: String,
    password: Option<String>,
    passphrase: Option<String>,
    private_key: Option<String>,
) -> Result<SessionId, ApiError> {
    xtshell_core::connector::launch_from_profile(
        (*runtime).clone(),
        (*profiles).clone(),
        (*mgr).clone(),
        id,
        password,
        passphrase,
        private_key,
    )
    .await
    .map_err(ApiError::from)
}

#[tauri::command]
pub async fn set_profile_secret(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
    password: Option<String>,
    passphrase: Option<String>,
    private_key: Option<String>,
) -> Result<(), ApiError> {
    profiles
        .lock()
        .await
        .set_profile_secret(&id, password, passphrase, private_key)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn create_folder(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    name: String,
    parent: Option<String>,
) -> Result<String, ApiError> {
    let id = profiles
        .lock()
        .await
        .create_folder(&name, parent)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(id)
}

#[tauri::command]
pub async fn rename_folder(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
    name: String,
) -> Result<(), ApiError> {
    profiles
        .lock()
        .await
        .rename_folder(&id, &name)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn delete_folder(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
) -> Result<(), ApiError> {
    profiles.lock().await.delete_folder(&id).map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn move_profile(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
    folder: Option<String>,
) -> Result<(), ApiError> {
    profiles
        .lock()
        .await
        .move_session(&id, folder)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn move_folder(
    runtime: State<'_, Arc<CoreRuntime>>,
    profiles: State<'_, SharedProfiles>,
    id: String,
    parent: Option<String>,
) -> Result<(), ApiError> {
    profiles
        .lock()
        .await
        .move_folder(&id, parent)
        .map_err(ApiError::from)?;
    runtime.events.profiles_changed();
    Ok(())
}

#[tauri::command]
pub async fn zmodem_start_receive(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    id: SessionId,
    dir: String,
) -> Result<(), ApiError> {
    xtshell_core::zmodem::start_receiver(
        runtime.events.clone(),
        runtime.data_dir.clone(),
        (*mgr).clone(),
        &runtime.zmodem,
        &id,
        Some(dir),
    )
    .map_err(ApiError::from)?;
    Ok(())
}

#[tauri::command]
pub async fn zmodem_send_files(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    id: SessionId,
    paths: Vec<String>,
) -> Result<(), ApiError> {
    xtshell_core::zmodem::start_sender(
        runtime.events.clone(),
        (*mgr).clone(),
        &runtime.zmodem,
        &id,
        paths,
    )
    .map_err(ApiError::from)?;
    Ok(())
}

#[tauri::command]
pub async fn zmodem_resolve_conflict(
    temp: String,
    dest: String,
    choice: String,
) -> Result<(), ApiError> {
    xtshell_core::zmodem::resolve_conflict(&temp, &dest, &choice)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn zmodem_cancel(
    runtime: State<'_, Arc<CoreRuntime>>,
    mgr: State<'_, SharedManager>,
    id: SessionId,
) -> Result<(), ApiError> {
    xtshell_core::zmodem::cancel_transfer(&*runtime.events, (*mgr).clone(), &runtime.zmodem, &id).await;
    Ok(())
}

// ---------- SFTP ----------

#[tauri::command]
pub async fn sftp_connect(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    path: Option<String>,
) -> Result<(String, Vec<SftpEntryDto>), ApiError> {
    xtshell_core::sftp::connect(&runtime.sftp, &id, path)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_disconnect(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
) -> Result<(), ApiError> {
    xtshell_core::sftp::disconnect(&runtime.sftp, &id).await;
    Ok(())
}

#[tauri::command]
pub async fn sftp_list(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    path: String,
) -> Result<Vec<SftpEntryDto>, ApiError> {
    xtshell_core::sftp::list(&runtime.sftp, &id, &path)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_mkdir(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    path: String,
) -> Result<(), ApiError> {
    xtshell_core::sftp::mkdir(&runtime.sftp, &id, &path)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_remove(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    path: String,
    is_dir: bool,
) -> Result<(), ApiError> {
    xtshell_core::sftp::remove(&runtime.sftp, &id, &path, is_dir)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_rename(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    old_path: String,
    new_path: String,
) -> Result<(), ApiError> {
    xtshell_core::sftp::rename(&runtime.sftp, &id, &old_path, &new_path)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_check_upload(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    remote_dir: String,
    names: Vec<String>,
) -> Result<Vec<String>, ApiError> {
    xtshell_core::sftp::check_upload(&runtime.sftp, &id, &remote_dir, &names)
        .await
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_upload(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    remote_dir: String,
    local_paths: Vec<String>,
    policy: String,
) -> Result<(u32, u32), ApiError> {
    xtshell_core::sftp::upload(
        &*runtime.events,
        &runtime.sftp,
        &id,
        &remote_dir,
        &local_paths,
        &policy,
    )
    .await
    .map_err(ApiError::from)
}

#[tauri::command]
pub async fn sftp_download(
    runtime: State<'_, Arc<CoreRuntime>>,
    id: SessionId,
    remote: String,
    local: String,
) -> Result<u64, ApiError> {
    xtshell_core::sftp::download(&*runtime.events, &runtime.sftp, &id, &remote, &local)
        .await
        .map_err(ApiError::from)
}
