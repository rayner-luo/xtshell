//! Software-rendered native host: winit + egui-winit + CPU rasterizer + softbuffer.
//!
//! This path does not create an eframe event loop or any GPU API context, so
//! it can run inside a basic-display Windows Server 2016 RDP session.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;

use egui::ViewportId;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::app::XtShellApp;
use crate::cpu_renderer::CpuRenderer;

#[derive(Debug)]
enum UserEvent {
    RequestRepaint { when: Instant },
}

type SoftContext = softbuffer::Context<winit::event_loop::OwnedDisplayHandle>;
type SoftSurface = softbuffer::Surface<winit::event_loop::OwnedDisplayHandle, Arc<Window>>;

struct SoftwareHost {
    ctx: egui::Context,
    app: XtShellApp,
    title: String,
    surface_ctx: SoftContext,
    window: Option<Arc<Window>>,
    egui_state: Option<egui_winit::State>,
    surface: Option<SoftSurface>,
    renderer: CpuRenderer,
    next_repaint: Option<Instant>,
    fatal_error: Option<String>,
}

impl SoftwareHost {
    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let SoftwareHost {
            ctx,
            app,
            window,
            egui_state,
            surface,
            renderer,
            ..
        } = self;
        let (Some(window), Some(state), Some(surface)) =
            (window.as_ref(), egui_state.as_mut(), surface.as_mut())
        else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };

        let raw_input = state.take_egui_input(window.as_ref());
        let full_output = ctx.run_ui(raw_input, |ui| app.show_ui(ui));
        let egui::FullOutput {
            platform_output,
            mut textures_delta,
            shapes,
            pixels_per_point,
            viewport_output,
        } = full_output;

        state.handle_platform_output(window.as_ref(), platform_output);

        if let Some(output) = viewport_output.get(&ViewportId::ROOT) {
            for command in &output.commands {
                match command {
                    egui::ViewportCommand::Close => event_loop.exit(),
                    egui::ViewportCommand::Title(title) => window.set_title(title),
                    egui::ViewportCommand::Visible(visible) => window.set_visible(*visible),
                    egui::ViewportCommand::Minimized(minimized) => {
                        window.set_minimized(*minimized);
                    }
                    egui::ViewportCommand::Maximized(maximized) => {
                        window.set_maximized(*maximized);
                    }
                    egui::ViewportCommand::InnerSize(size) => {
                        let _ = window.request_inner_size(LogicalSize::new(
                            size.x as f64,
                            size.y as f64,
                        ));
                    }
                    egui::ViewportCommand::StartDrag => {
                        let _ = window.drag_window();
                    }
                    egui::ViewportCommand::CursorPosition(position) => {
                        let _ = window.set_cursor_position(winit::dpi::LogicalPosition::new(
                            position.x as f64,
                            position.y as f64,
                        ));
                    }
                    _ => {}
                }
            }
        }

        renderer.apply_textures(&mut textures_delta);
        let primitives = ctx.tessellate(shapes, pixels_per_point);
        renderer.render(
            size.width as usize,
            size.height as usize,
            &primitives,
            pixels_per_point,
            [12, 12, 12],
        );

        if let Err(error) = surface.resize(width, height) {
            xtshell_core::applog::error(&format!("软件渲染 surface 调整大小失败: {error}"));
            return;
        }
        let mut buffer = match surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                xtshell_core::applog::error(&format!("软件渲染 buffer 获取失败: {error}"));
                return;
            }
        };
        let pixels = renderer.pixels();
        if buffer.len() >= pixels.len() {
            buffer[..pixels.len()].copy_from_slice(pixels);
        }
        if let Err(error) = buffer.present() {
            xtshell_core::applog::error(&format!("软件渲染画面提交失败: {error}"));
        }
    }
}

impl ApplicationHandler<UserEvent> for SoftwareHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
            return;
        }
        let mut attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(LogicalSize::new(1100.0, 720.0))
            .with_min_inner_size(LogicalSize::new(680.0, 420.0));
        if let Some(icon) = super::load_icon() {
            if let Ok(icon) = winit::window::Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height) {
                attributes = attributes.with_window_icon(Some(icon));
            }
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                let message = format!("创建软件渲染窗口失败: {error}");
                xtshell_core::applog::error(&message);
                self.fatal_error = Some(message);
                event_loop.exit();
                return;
            }
        };
        let mut state = egui_winit::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(8192),
        );
        state.set_clipboard_shortcuts(false);
        let surface = match softbuffer::Surface::new(&self.surface_ctx, window.clone()) {
            Ok(surface) => surface,
            Err(error) => {
                let message = format!("初始化软件显示表面失败: {error}");
                xtshell_core::applog::error(&message);
                self.fatal_error = Some(message);
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window);
        self.egui_state = Some(state);
        self.surface = Some(surface);
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.window.as_ref().map(|window| window.id()) != Some(window_id) {
            return;
        }
        let response = match (self.window.as_ref(), self.egui_state.as_mut()) {
            (Some(window), Some(state)) => Some(state.on_window_event(window.as_ref(), &event)),
            _ => None,
        };
        if matches!(event, WindowEvent::RedrawRequested) {
            self.draw(event_loop);
            return;
        }
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
            return;
        }
        if matches!(
            event,
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
        ) {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }
        if response.is_some_and(|response| response.repaint) {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::RequestRepaint { when } => {
                self.next_repaint = Some(match self.next_repaint {
                    Some(current) => current.min(when),
                    None => when,
                });
                self.about_to_wait(event_loop);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        match self.next_repaint {
            Some(deadline) if deadline <= now => {
                self.next_repaint = None;
                if let Some(window) = self.window.as_ref() {
                    if window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false) {
                        window.request_redraw();
                    }
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(deadline) => {
                event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            }
            None => {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }
}

pub(crate) fn run_software() -> Result<(), String> {
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    let event_loop = EventLoop::with_user_event()
        .build()
        .map_err(|error| format!("创建软件渲染事件循环失败: {error}"))?;
    let proxy = event_loop.create_proxy();
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    ctx.options_mut(|options| {
        options.max_passes = 2.try_into().unwrap();
    });
    ctx.set_request_repaint_callback(move |info| {
        let when = Instant::now() + info.delay;
        let _ = proxy.send_event(UserEvent::RequestRepaint { when });
    });
    let app = XtShellApp::new_with_context(&ctx);
    let surface_ctx = softbuffer::Context::new(event_loop.owned_display_handle())
        .map_err(|error| format!("初始化软件显示上下文失败: {error}"))?;
    let mut host = SoftwareHost {
        ctx,
        app,
        title,
        surface_ctx,
        window: None,
        egui_state: None,
        surface: None,
        renderer: CpuRenderer::new(),
        next_repaint: None,
        fatal_error: None,
    };
    let run_result = event_loop
        .run_app(&mut host)
        .map_err(|error| format!("软件渲染事件循环失败: {error}"));
    if let Some(error) = host.fatal_error.take() {
        return Err(error);
    }
    run_result
}

pub(crate) fn relaunch_software() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("无法定位当前程序以启动软件渲染回退: {error}"))?;
    let mut command = std::process::Command::new(executable);
    for argument in std::env::args_os().skip(1) {
        command.arg(argument);
    }
    command.arg("--software");
    command.env("XTSHELL_RENDERER", "software");
    command.env("XTSHELL_NO_STARTUP_DIALOG", "1");
    let status = command
        .status()
        .map_err(|error| format!("启动软件渲染回退进程失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("软件渲染回退进程异常退出: {status}"))
    }
}
