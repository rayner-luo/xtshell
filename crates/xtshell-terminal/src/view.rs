use std::time::Duration;

use alacritty_terminal::index::Point as TerminalGridPoint;
use alacritty_terminal::term::cell;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use alacritty_terminal::grid::{Dimensions, Grid};
use egui::epaint::RectShape;
use egui::Modifiers;
use egui::MouseWheelUnit;
use egui::Shape;
use egui::Widget;
use egui::{Align2, Painter, Pos2, Rect, Response, Stroke, Vec2};
use egui::{CornerRadius, EventFilter, Key};
use egui::{Id, PointerButton};

use crate::backend::BackendCommand;
use crate::backend::TerminalBackend;
use crate::backend::{LinkAction, MouseButton, SelectionType};
use crate::bindings::Binding;
use crate::bindings::{BindingAction, BindingsLayout, InputKind};
use crate::font::TerminalFont;
use crate::theme::TerminalTheme;
use crate::types::Size;

const EGUI_TERM_WIDGET_ID_PREFIX: &str = "egui_term::instance::";
const TERMINAL_PADDING: f32 = 5.0;
const TERMINAL_SCROLLBAR_GUTTER: f32 = 8.0;
const TERMINAL_SCROLLBAR_WIDTH: f32 = 4.0;
const TERMINAL_SCROLLBAR_MIN_THUMB: f32 = 24.0;
const CURSOR_BLINK_PERIOD: f64 = 1.0;
const CURSOR_BLINK_ON: f64 = 0.5;

#[derive(Debug, Clone)]
enum InputAction {
    BackendCall(BackendCommand),
    WriteToClipboard(String),
    Ignore,
}

#[derive(Clone, Default)]
pub struct TerminalViewState {
    is_dragged: bool,
    selection_moved: bool,
    copy_pending: bool,
    scroll_pixels: f32,
    current_mouse_position_on_grid: TerminalGridPoint,
    preedit: String,
    scrollbar_dragging: bool,
    scrollbar_grab_offset: f32,
    /// When the current cursor blink cycle started; reset on input/cursor move.
    cursor_blink_epoch: Option<f64>,
    /// Cursor position last seen, used to restart blinking after cursor moves.
    cursor_blink_point: Option<TerminalGridPoint>,
}

pub struct TerminalView<'a> {
    widget_id: Id,
    has_focus: bool,
    size: Vec2,
    backend: &'a mut TerminalBackend,
    font: TerminalFont,
    theme: TerminalTheme,
    bindings_layout: BindingsLayout,
    show_scrollbar: bool,
}

#[derive(Clone, Copy)]
struct ScrollbarMetrics {
    track: Rect,
    thumb: Rect,
    hit: Rect,
    history: usize,
    offset: usize,
}

fn scrollbar_metrics(panel_rect: Rect, grid: &Grid<cell::Cell>) -> Option<ScrollbarMetrics> {
    let track_top = panel_rect.top() + TERMINAL_PADDING;
    let track_bottom = panel_rect.bottom() - TERMINAL_PADDING;
    let track_height = track_bottom - track_top;
    if track_height <= 1.0 {
        return None;
    }
    let track_right = panel_rect.right() - 2.0;
    let track_left = track_right - TERMINAL_SCROLLBAR_WIDTH;
    let track = Rect::from_min_max(
        Pos2::new(track_left, track_top),
        Pos2::new(track_right, track_bottom),
    );
    let screen_lines = grid.screen_lines().max(1);
    let history = grid.history_size();
    let total = (screen_lines + history).max(1);
    let min_thumb = TERMINAL_SCROLLBAR_MIN_THUMB.min(track_height);
    let thumb_height =
        (track_height * screen_lines as f32 / total as f32).clamp(min_thumb, track_height);
    let free = (track_height - thumb_height).max(0.0);
    let offset = grid.display_offset().min(history);
    let top_fraction = if history == 0 {
        0.0
    } else {
        (history - offset) as f32 / history as f32
    };
    let thumb_top = track_top + free * top_fraction;
    let thumb = Rect::from_min_size(
        Pos2::new(track_left, thumb_top),
        Vec2::new(TERMINAL_SCROLLBAR_WIDTH, thumb_height),
    );
    // Include a few points of slack on both sides so the thin bar is easy to grab.
    let hit = Rect::from_min_max(
        Pos2::new(track_left - 3.0, track_top),
        Pos2::new(panel_rect.right() - 1.0, track_bottom),
    );
    Some(ScrollbarMetrics {
        track,
        thumb,
        hit,
        history,
        offset,
    })
}

fn scrollbar_target_offset(metrics: &ScrollbarMetrics, pointer_y: f32, grab_offset: f32) -> usize {
    if metrics.history == 0 {
        return 0;
    }
    let free = (metrics.track.height() - metrics.thumb.height()).max(0.0);
    if free <= 0.0 {
        return metrics.history;
    }
    let top = (pointer_y - grab_offset - metrics.track.top()) / free;
    let fraction = 1.0 - top.clamp(0.0, 1.0);
    (metrics.history as f32 * fraction).round() as usize
}

impl Widget for TerminalView<'_> {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let (layout, painter) = ui.allocate_painter(self.size, egui::Sense::click());

        let widget_id = self.widget_id;
        let mut state = ui.memory(|m| {
            m.data
                .get_temp::<TerminalViewState>(widget_id)
                .unwrap_or_default()
        });

        self.focus(&layout)
            .resize(&layout)
            .process_input(&layout, &mut state)
            .show(&mut state, &layout, &painter);

        ui.memory_mut(|m| m.data.insert_temp(widget_id, state));
        layout
    }
}

impl<'a> TerminalView<'a> {
    pub fn new(ui: &mut egui::Ui, backend: &'a mut TerminalBackend) -> Self {
        let widget_id =
            ui.make_persistent_id(format!("{}{}", EGUI_TERM_WIDGET_ID_PREFIX, backend.id()));

        Self {
            widget_id,
            has_focus: false,
            size: ui.available_size(),
            backend,
            font: TerminalFont::default(),
            theme: TerminalTheme::default(),
            bindings_layout: BindingsLayout::new(),
            show_scrollbar: false,
        }
    }

    #[inline]
    pub fn set_theme(mut self, theme: TerminalTheme) -> Self {
        self.theme = theme;
        self
    }

    #[inline]
    pub fn set_font(mut self, font: TerminalFont) -> Self {
        self.font = font;
        self
    }

    #[inline]
    pub fn set_focus(mut self, has_focus: bool) -> Self {
        self.has_focus = has_focus;
        self
    }

    /// Show or hide the vertical scrollbar on the right edge of the terminal.
    pub fn set_scrollbar_visible(mut self, visible: bool) -> Self {
        self.show_scrollbar = visible;
        self
    }

    #[inline]
    pub fn set_size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    #[inline]
    pub fn add_bindings(mut self, bindings: Vec<(Binding<InputKind>, BindingAction)>) -> Self {
        self.bindings_layout.add_bindings(bindings);
        self
    }

    fn focus(self, layout: &Response) -> Self {
        // Only request focus when explicitly asked. Never surrender focus here:
        // the app decides when the terminal should take focus so text fields in
        // dialogs/side panels can keep keyboard focus.
        if self.has_focus {
            layout.request_focus();
        }

        self
    }

    fn resize(self, layout: &Response) -> Self {
        let mut size = layout.rect.shrink(TERMINAL_PADDING).size();
        if self.show_scrollbar {
            size.x = (size.x - TERMINAL_SCROLLBAR_GUTTER).max(1.0);
        }
        self.backend.process_command(BackendCommand::Resize(
            Size::from(size),
            self.font.font_measure(&layout.ctx),
        ));

        self
    }

    fn process_input(self, layout: &Response, state: &mut TerminalViewState) -> Self {
        let has_focus = layout.has_focus();
        if !has_focus {
            state.preedit.clear();
            state.cursor_blink_epoch = None;
        } else {
            // The terminal owns Tab, arrows and Escape while focused: otherwise egui
            // moves keyboard focus between widgets/menus instead of sending the key
            // to the shell (breaking Tab completion and terminal key sequences).
            layout.ctx.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    layout.id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        let pointer_inside = layout.contains_pointer();
        let scrollbar = if self.show_scrollbar {
            scrollbar_metrics(layout.rect, &self.backend.last_content().grid)
        } else {
            None
        };
        let mut scrollbar_offset = scrollbar.map(|metrics| metrics.offset);

        let modifiers = layout.ctx.input(|i| i.modifiers);
        let events = layout.ctx.input(|i| i.events.clone());
        if has_focus
            && events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_)
                        | egui::Event::Key { .. }
                        | egui::Event::Paste(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                )
            })
        {
            // Keep the cursor solid while the user is typing/clicking and start a
            // fresh blink cycle after the input handler has run.
            state.cursor_blink_epoch = Some(layout.ctx.input(|i| i.time));
        }
        for event in events {
            let mut input_actions = vec![];
            let mut handled_by_scrollbar = false;
            if let Some(metrics) = scrollbar.as_ref() {
                match &event {
                    egui::Event::PointerButton {
                        button: PointerButton::Primary,
                        pressed: true,
                        pos,
                        ..
                    } if metrics.hit.contains(*pos) => {
                        state.scrollbar_dragging = true;
                        state.is_dragged = false;
                        state.scrollbar_grab_offset = if metrics.thumb.contains(*pos) {
                            pos.y - metrics.thumb.top()
                        } else {
                            metrics.thumb.height() * 0.5
                        };
                        let target = scrollbar_target_offset(
                            metrics,
                            pos.y,
                            state.scrollbar_grab_offset,
                        );
                        let delta = target as i32 - scrollbar_offset.unwrap_or(0) as i32;
                        if delta != 0 {
                            self.backend.process_command(BackendCommand::Scroll(delta));
                            scrollbar_offset = Some(target);
                        }
                        if !has_focus {
                            layout.request_focus();
                        }
                        handled_by_scrollbar = true;
                    }
                    egui::Event::PointerButton {
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    } if state.scrollbar_dragging => {
                        state.scrollbar_dragging = false;
                        handled_by_scrollbar = true;
                    }
                    egui::Event::PointerMoved(pos) if state.scrollbar_dragging => {
                        let target = scrollbar_target_offset(
                            metrics,
                            pos.y,
                            state.scrollbar_grab_offset,
                        );
                        let delta = target as i32 - scrollbar_offset.unwrap_or(0) as i32;
                        if delta != 0 {
                            self.backend.process_command(BackendCommand::Scroll(delta));
                            scrollbar_offset = Some(target);
                        }
                        handled_by_scrollbar = true;
                    }
                    _ => {}
                }
            }
            if handled_by_scrollbar {
                continue;
            }
            if !has_focus {
                continue;
            }
            let is_pointer_event = matches!(
                event,
                egui::Event::MouseWheel { .. }
                    | egui::Event::PointerButton { .. }
                    | egui::Event::PointerMoved(_)
            );
            if is_pointer_event && !pointer_inside && !state.is_dragged {
                continue;
            }

            match event {
                egui::Event::Text(_)
                | egui::Event::Key { .. }
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_) => input_actions.push(process_keyboard_event(
                    event,
                    self.backend,
                    &self.bindings_layout,
                    modifiers,
                )),
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    state.preedit = text;
                }
                // IME 提交的文本（中文/日文等）。
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    state.preedit.clear();
                    input_actions.push(InputAction::BackendCall(BackendCommand::Write(
                        text.into_bytes(),
                    )));
                }
                egui::Event::MouseWheel { unit, delta, .. } => input_actions.push(
                    process_mouse_wheel(state, self.font.font_type().size, unit, delta),
                ),
                egui::Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    pos,
                    ..
                } => input_actions.push(process_button_click(
                    state,
                    layout,
                    self.backend,
                    &self.bindings_layout,
                    button,
                    pos,
                    &modifiers,
                    pressed,
                )),
                egui::Event::PointerMoved(pos) => {
                    input_actions = process_mouse_move(state, layout, self.backend, pos, &modifiers)
                }
                _ => {}
            };

            for action in input_actions {
                match action {
                    InputAction::BackendCall(cmd) => {
                        self.backend.process_command(cmd);
                    }
                    InputAction::WriteToClipboard(data) => {
                        layout.ctx.copy_text(data);
                    }
                    InputAction::Ignore => {}
                }
            }
        }

        if let Some(metrics) = scrollbar.as_ref() {
            if let Some(pointer) = layout.ctx.input(|i| i.pointer.hover_pos()) {
                if metrics.hit.contains(pointer) || state.scrollbar_dragging {
                    layout.ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
            }
        }

        if state.copy_pending {
            state.copy_pending = false;
            self.backend.sync();
            let selected = self.backend.selectable_content();
            if !selected.is_empty() {
                layout.ctx.copy_text(selected);
            }
        }

        self
    }

    fn show(self, state: &mut TerminalViewState, layout: &Response, painter: &Painter) {
        let content = self.backend.sync();
        let panel_rect = layout.rect;
        let content_rect = panel_rect.shrink(TERMINAL_PADDING);
        let layout_min = content_rect.min;
        let cell_height = content.terminal_size.cell_height as f32;
        let cell_width = content.terminal_size.cell_width as f32;
        let global_bg = self.theme.get_color(Color::Named(NamedColor::Background));

        let cursor_point = content.grid.cursor.point;
        let now = layout.ctx.input(|i| i.time);
        if state.cursor_blink_point != Some(cursor_point) {
            state.cursor_blink_point = Some(cursor_point);
            state.cursor_blink_epoch = Some(now);
        }
        let blink_epoch = *state.cursor_blink_epoch.get_or_insert(now);
        let blink_elapsed = (now - blink_epoch).max(0.0);
        let cursor_visible = !layout.has_focus()
            || blink_elapsed % CURSOR_BLINK_PERIOD < CURSOR_BLINK_ON;
        if layout.has_focus() {
            let phase = blink_elapsed % CURSOR_BLINK_PERIOD;
            let until_next = if phase < CURSOR_BLINK_ON {
                CURSOR_BLINK_ON - phase
            } else {
                CURSOR_BLINK_PERIOD - phase
            };
            layout
                .ctx
                .request_repaint_after(Duration::from_secs_f64(until_next.max(0.001)));

            let cursor_y = layout_min.y
                + cell_height * (cursor_point.line.0 + content.grid.display_offset() as i32) as f32;
            let cursor_rect = Rect::from_min_size(
                Pos2::new(
                    layout_min.x + cell_width * cursor_point.column.0 as f32,
                    cursor_y,
                ),
                Vec2::new(cell_width, cell_height),
            );
            layout.ctx.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Terminal,
                    rect: content_rect,
                    cursor_rect,
                    should_interrupt_composition: false,
                });
            });
        }
        // Do not clear `o.ime` when the terminal is unfocused: widgets rendered
        // earlier in the frame (e.g. the sidebar tree inline editor) may own IME
        // input and have already published their IME cursor area. The frame's
        // default `ime` is already `None` when nobody owns it.

        let mut shapes = vec![Shape::Rect(RectShape::filled(
            Rect::from_min_max(panel_rect.min, panel_rect.max),
            CornerRadius::ZERO,
            global_bg,
        ))];

        for indexed in content.grid.display_iter() {
            let flags = indexed.cell.flags;
            let is_wide_char_spacer = flags.contains(cell::Flags::WIDE_CHAR_SPACER);
            if is_wide_char_spacer {
                continue;
            }

            let is_wide_char = flags.contains(cell::Flags::WIDE_CHAR);
            let is_inverse = flags.contains(cell::Flags::INVERSE);
            let is_dim = flags.intersects(cell::Flags::DIM | cell::Flags::DIM_BOLD);
            let is_selected = content
                .selectable_range
                .is_some_and(|r| r.contains(indexed.point));
            let is_hovered_hyperling = content.hovered_hyperlink.as_ref().is_some_and(|r| {
                r.contains(&indexed.point) && r.contains(&state.current_mouse_position_on_grid)
            });

            let x = layout_min.x + (cell_width * indexed.point.column.0 as f32);
            let line_num = indexed.point.line.0 + content.grid.display_offset() as i32;
            let y = layout_min.y + (cell_height * line_num as f32);

            let mut fg = self.theme.get_color(indexed.fg);
            let mut bg = self.theme.get_color(indexed.bg);
            let cell_width = if is_wide_char {
                cell_width * 2.0
            } else {
                cell_width
            };

            if is_dim {
                fg = fg.linear_multiply(0.7);
            }

            if is_inverse || is_selected {
                std::mem::swap(&mut fg, &mut bg);
            }

            if global_bg != bg {
                shapes.push(Shape::Rect(RectShape::filled(
                    Rect::from_min_size(
                        Pos2::new(x, y),
                        // + 1.0 is to fill grid border
                        Vec2::new(cell_width + 1., cell_height + 1.),
                    ),
                    CornerRadius::ZERO,
                    bg,
                )));
            }

            // Handle hovered hyperlink underline
            if is_hovered_hyperling {
                let underline_height = y + cell_height;
                shapes.push(Shape::LineSegment {
                    points: [
                        Pos2::new(x, underline_height),
                        Pos2::new(x + cell_width, underline_height),
                    ],
                    stroke: Stroke::new(cell_height * 0.15, fg),
                });
            }

            // Handle cursor rendering. Some shells (notably after Tab
            // completion on Linux/network devices) leave the cursor sitting
            // on the final character. A block cursor must invert the glyph
            // under it; otherwise foreground-on-foreground makes that letter
            // look missing.
            let mut cursor_text_color: Option<egui::Color32> = None;
            if cursor_visible && content.grid.cursor.point == indexed.point {
                let cursor_color = self.theme.get_color(content.cursor.fg);
                shapes.push(Shape::Rect(RectShape::filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_width, cell_height)),
                    CornerRadius::default(),
                    cursor_color,
                )));
                cursor_text_color = Some(if fg == cursor_color { bg } else { fg });
            }

            // Draw text content
            if indexed.c != ' ' && indexed.c != '\t' {
                let text_color = cursor_text_color.unwrap_or(fg);
                shapes.push(painter.fonts_mut(|c| {
                    Shape::text(
                        c,
                        Pos2 {
                            x: x + (cell_width / 2.0),
                            y,
                        },
                        Align2::CENTER_TOP,
                        indexed.c,
                        self.font.font_type(),
                        text_color,
                    )
                }));
            }
        }

        if !state.preedit.is_empty() {
            let cursor_point = content.grid.cursor.point;
            let line_num = cursor_point.line.0 + content.grid.display_offset() as i32;
            let mut x = layout_min.x + cell_width * cursor_point.column.0 as f32;
            let y = layout_min.y + cell_height * line_num as f32;
            let fg = self.theme.get_color(Color::Named(NamedColor::Foreground));
            let bg = self.theme.get_color(Color::Named(NamedColor::Background));
            let preedit = state.preedit.clone();
            for ch in preedit.chars() {
                let cell_w = if ch.is_ascii() {
                    cell_width
                } else {
                    cell_width * 2.0
                };
                shapes.push(Shape::Rect(RectShape::filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w + 1.0, cell_height)),
                    CornerRadius::ZERO,
                    bg,
                )));
                shapes.push(painter.fonts_mut(|fonts| {
                    Shape::text(
                        fonts,
                        Pos2::new(x + cell_w / 2.0, y),
                        Align2::CENTER_TOP,
                        ch,
                        self.font.font_type(),
                        fg,
                    )
                }));
                shapes.push(Shape::LineSegment {
                    points: [
                        Pos2::new(x, y + cell_height - 1.0),
                        Pos2::new(x + cell_w, y + cell_height - 1.0),
                    ],
                    stroke: Stroke::new(1.0, fg),
                });
                x += cell_w;
            }
        }

        if self.show_scrollbar {
            if let Some(metrics) = scrollbar_metrics(panel_rect, &content.grid) {
                let fg = self.theme.get_color(Color::Named(NamedColor::Foreground));
                let track = egui::Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 32);
                let thumb_alpha = if state.scrollbar_dragging { 180 } else { 112 };
                let thumb = egui::Color32::from_rgba_unmultiplied(
                    fg.r(),
                    fg.g(),
                    fg.b(),
                    thumb_alpha,
                );
                shapes.push(Shape::Rect(RectShape::filled(
                    metrics.track,
                    CornerRadius::same(2),
                    track,
                )));
                shapes.push(Shape::Rect(RectShape::filled(
                    metrics.thumb,
                    CornerRadius::same(2),
                    thumb,
                )));
            }
        }

        painter.extend(shapes);
    }
}

fn process_keyboard_event(
    event: egui::Event,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    modifiers: Modifiers,
) -> InputAction {
    match event {
        egui::Event::Text(text) => process_text_event(&text, modifiers, backend, bindings_layout),
        egui::Event::Paste(text) => InputAction::BackendCall(
            #[cfg(not(any(target_os = "ios", target_os = "macos")))]
            if modifiers.contains(Modifiers::COMMAND | Modifiers::SHIFT) {
                BackendCommand::Write(text.as_bytes().to_vec())
            } else {
                // Hotfix - Send ^V when there's not selection on view.
                BackendCommand::Write([0x16].to_vec())
            },
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            {
                BackendCommand::Write(text.as_bytes().to_vec())
            },
        ),
        egui::Event::Copy => {
            #[cfg(not(any(target_os = "ios", target_os = "macos")))]
            if modifiers.contains(Modifiers::COMMAND | Modifiers::SHIFT) {
                let content = backend.selectable_content();
                InputAction::WriteToClipboard(content)
            } else {
                // Hotfix - Send ^C when there's not selection on view.
                InputAction::BackendCall(BackendCommand::Write([0x3].to_vec()))
            }
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            {
                let content = backend.selectable_content();
                InputAction::WriteToClipboard(content)
            }
        }
        egui::Event::Cut => InputAction::BackendCall(BackendCommand::Write([0x18].to_vec())),
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => process_keyboard_key(backend, bindings_layout, key, modifiers, pressed),
        _ => InputAction::Ignore,
    }
}

fn process_text_event(
    text: &str,
    modifiers: Modifiers,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
) -> InputAction {
    if let Some(key) = Key::from_name(text) {
        if bindings_layout.get_action(
            InputKind::KeyCode(key),
            modifiers,
            backend.last_content().terminal_mode,
        ) == BindingAction::Ignore
        {
            InputAction::BackendCall(BackendCommand::Write(text.as_bytes().to_vec()))
        } else {
            InputAction::Ignore
        }
    } else {
        InputAction::BackendCall(BackendCommand::Write(text.as_bytes().to_vec()))
    }
}

fn process_keyboard_key(
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    key: Key,
    modifiers: Modifiers,
    pressed: bool,
) -> InputAction {
    if !pressed {
        return InputAction::Ignore;
    }

    let terminal_mode = backend.last_content().terminal_mode;
    let binding_action =
        bindings_layout.get_action(InputKind::KeyCode(key), modifiers, terminal_mode);

    match binding_action {
        BindingAction::Char(c) => {
            let mut buf = [0, 0, 0, 0];
            let str = c.encode_utf8(&mut buf);
            InputAction::BackendCall(BackendCommand::Write(str.as_bytes().to_vec()))
        }
        BindingAction::Esc(seq) => {
            InputAction::BackendCall(BackendCommand::Write(seq.as_bytes().to_vec()))
        }
        _ => InputAction::Ignore,
    }
}

fn process_mouse_wheel(
    state: &mut TerminalViewState,
    font_size: f32,
    unit: MouseWheelUnit,
    delta: Vec2,
) -> InputAction {
    match unit {
        MouseWheelUnit::Line => {
            let lines = delta.y.signum() * delta.y.abs().ceil();
            InputAction::BackendCall(BackendCommand::Scroll(lines as i32))
        }
        MouseWheelUnit::Point => {
            state.scroll_pixels -= delta.y;
            let lines = (state.scroll_pixels / font_size).trunc();
            state.scroll_pixels %= font_size;
            if lines != 0.0 {
                InputAction::BackendCall(BackendCommand::Scroll(-lines as i32))
            } else {
                InputAction::Ignore
            }
        }
        MouseWheelUnit::Page => InputAction::Ignore,
    }
}

fn process_button_click(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    button: PointerButton,
    position: Pos2,
    modifiers: &Modifiers,
    pressed: bool,
) -> InputAction {
    match button {
        PointerButton::Primary => process_left_button(
            state,
            layout,
            backend,
            bindings_layout,
            position,
            modifiers,
            pressed,
        ),
        _ => InputAction::Ignore,
    }
}

fn process_left_button(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    position: Pos2,
    modifiers: &Modifiers,
    pressed: bool,
) -> InputAction {
    let terminal_mode = backend.last_content().terminal_mode;
    if terminal_mode.intersects(TermMode::MOUSE_MODE) {
        InputAction::BackendCall(BackendCommand::MouseReport(
            MouseButton::LeftButton,
            *modifiers,
            state.current_mouse_position_on_grid,
            pressed,
        ))
    } else if pressed {
        process_left_button_pressed(state, layout, position)
    } else {
        process_left_button_released(state, layout, backend, bindings_layout, position, modifiers)
    }
}

fn process_left_button_pressed(
    state: &mut TerminalViewState,
    layout: &Response,
    position: Pos2,
) -> InputAction {
    state.is_dragged = true;
    state.selection_moved = false;
    InputAction::BackendCall(build_start_select_command(layout, position))
}

fn process_left_button_released(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    position: Pos2,
    modifiers: &Modifiers,
) -> InputAction {
    state.is_dragged = false;
    if layout.double_clicked() || layout.triple_clicked() {
        state.copy_pending = true;
        state.selection_moved = false;
        InputAction::BackendCall(build_start_select_command(layout, position))
    } else {
        if state.selection_moved {
            state.copy_pending = true;
        }
        state.selection_moved = false;
        let terminal_content = backend.last_content();
        let binding_action = bindings_layout.get_action(
            InputKind::Mouse(PointerButton::Primary),
            *modifiers,
            terminal_content.terminal_mode,
        );

        if binding_action == BindingAction::LinkOpen {
            InputAction::BackendCall(BackendCommand::ProcessLink(
                LinkAction::Open,
                state.current_mouse_position_on_grid,
            ))
        } else {
            InputAction::Ignore
        }
    }
}

fn build_start_select_command(layout: &Response, cursor_position: Pos2) -> BackendCommand {
    let selection_type = if layout.double_clicked() {
        SelectionType::Semantic
    } else if layout.triple_clicked() {
        SelectionType::Lines
    } else {
        SelectionType::Simple
    };

    let content_min = layout.rect.min + Vec2::splat(TERMINAL_PADDING);
    BackendCommand::SelectStart(
        selection_type,
        cursor_position.x - content_min.x,
        cursor_position.y - content_min.y,
    )
}

fn process_mouse_move(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    position: Pos2,
    modifiers: &Modifiers,
) -> Vec<InputAction> {
    let terminal_content = backend.last_content();
    let content_min = layout.rect.min + Vec2::splat(TERMINAL_PADDING);
    let cursor_x = position.x - content_min.x;
    let cursor_y = position.y - content_min.y;
    state.current_mouse_position_on_grid = TerminalBackend::selection_point(
        cursor_x,
        cursor_y,
        &terminal_content.terminal_size,
        terminal_content.grid.display_offset(),
    );

    let mut actions = vec![];
    // Handle command or selection update based on terminal mode and modifiers
    if state.is_dragged {
        let terminal_mode = terminal_content.terminal_mode;
        let cmd = if terminal_mode.contains(TermMode::MOUSE_MOTION) && modifiers.is_none() {
            InputAction::BackendCall(BackendCommand::MouseReport(
                MouseButton::LeftMove,
                *modifiers,
                state.current_mouse_position_on_grid,
                true,
            ))
        } else {
            state.selection_moved = true;
            InputAction::BackendCall(BackendCommand::SelectUpdate(cursor_x, cursor_y))
        };

        actions.push(cmd);
    }

    // Handle link hover if applicable
    if modifiers.command_only() {
        actions.push(InputAction::BackendCall(BackendCommand::ProcessLink(
            LinkAction::Hover,
            state.current_mouse_position_on_grid,
        )));
    }

    actions
}
