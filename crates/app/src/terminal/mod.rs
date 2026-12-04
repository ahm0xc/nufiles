//! The terminal panel under the file list: a login shell in the folder that is
//! open, drawn straight from alacritty's grid.

mod colors;
mod input;
mod session;

use std::path::{Path, PathBuf};

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Font, FontStyle,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, Styled, TextAlign, TextRun, UnderlineStyle, Window, actions,
    canvas, div, fill, font, point, px, size, svg,
};
use nufiles_core::{CursorShape, clamp_terminal_size};

use crate::theme::{self, MONO_FONT};
use session::{Session, SessionEvent};

actions!(terminal, [Copy, Paste, Clear]);

const PADDING: f32 = 6.0;

enum Phase {
    Idle,
    /// Waiting for the first layout so the shell starts at the right size.
    Starting {
        folder: PathBuf,
    },
    Running(Session),
    Failed {
        folder: PathBuf,
        message: SharedString,
    },
}

/// Emitted so the workspace can tell the file shortcuts to stand down while
/// the shell has the keyboard.
pub enum TerminalEvent {
    CloseRequested,
}

impl EventEmitter<TerminalEvent> for TerminalPanel {}

pub struct TerminalPanel {
    focus: FocusHandle,
    home: PathBuf,
    phase: Phase,
    next_id: u64,
    cell: Option<(Pixels, Pixels)>,
    /// The font size `cell` was measured at, from the settings.
    font_size: f32,
    /// Where the grid is drawn, to turn mouse positions into cells.
    grid_origin: Point<Pixels>,
    selecting: bool,
    _settings: gpui::Subscription,
    _events: Option<gpui::Task<()>>,
}

impl TerminalPanel {
    pub fn new(home: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            home,
            phase: Phase::Idle,
            next_id: 1,
            cell: None,
            font_size: f32::from(crate::settings::get(cx).terminal_font_size),
            grid_origin: Point::default(),
            selecting: false,
            _settings: cx.observe_global::<crate::settings::AppSettings>(|this, cx| {
                let size = f32::from(crate::settings::get(cx).terminal_font_size);
                if size != this.font_size {
                    // Measured again at the next layout, which also resizes the shell.
                    this.font_size = size;
                    this.cell = None;
                }
                cx.notify();
            }),
            _events: None,
        }
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    /// Shows the shell for `folder`: reopening in the same folder keeps the
    /// shell and everything it printed, another folder starts a fresh one.
    pub fn open(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let same = match &self.phase {
            Phase::Running(session) => session.folder == folder,
            Phase::Starting { folder: pending } => pending == folder,
            _ => false,
        };

        if !same {
            self.phase = Phase::Starting {
                folder: folder.to_path_buf(),
            };
            self._events = None;
        }

        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn folder_label(&self) -> Option<&Path> {
        match &self.phase {
            Phase::Idle => None,
            Phase::Starting { folder } | Phase::Failed { folder, .. } => Some(folder),
            Phase::Running(session) => Some(&session.folder),
        }
    }

    fn start_session(&mut self, folder: PathBuf, cols: u16, rows: u16, cx: &mut Context<Self>) {
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();
        let id = self.next_id;
        self.next_id += 1;

        match Session::start(id, &folder, &self.home, cols, rows, sender) {
            Ok(session) => {
                self.phase = Phase::Running(session);
                self._events = Some(cx.spawn(async move |this, cx| {
                    while let Some(event) = receiver.next().await {
                        // Coalesce a burst of output into one repaint.
                        let mut exited = None;
                        let mut clipboard = None;
                        let mut pending = Some(event);
                        while let Some(event) = pending.take().or_else(|| receiver.try_recv().ok())
                        {
                            match event {
                                SessionEvent::Output => {}
                                SessionEvent::Clipboard(text) => clipboard = Some(text),
                                SessionEvent::Exited(code) => exited = Some(code),
                            }
                        }

                        let alive = this.update(cx, |this, cx| {
                            if let Some(text) = clipboard {
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                            }
                            if let Some(code) = exited
                                && let Phase::Running(session) = &this.phase
                                && session.id == id
                            {
                                this.phase = Phase::Failed {
                                    folder: session.folder.clone(),
                                    message: format!("Shell exited with code {code}.").into(),
                                };
                            }
                            cx.notify();
                        });

                        if alive.is_err() || exited.is_some() {
                            break;
                        }
                    }
                }));
            }
            Err(message) => {
                self.phase = Phase::Failed {
                    folder,
                    message: message.into(),
                };
            }
        }
    }

    /// Fits the grid to `bounds`, starting the shell once its size is known.
    fn layout(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let font_size = self.font_size;
        let (cell_width, cell_height) = *self
            .cell
            .get_or_insert_with(|| measure_cell(window, font_size));
        self.grid_origin = bounds.origin + point(px(PADDING), px(PADDING / 2.0));

        let width = f32::from(bounds.size.width) - PADDING * 2.0;
        let height = f32::from(bounds.size.height) - PADDING;
        let (cols, rows) = clamp_terminal_size(
            (width / f32::from(cell_width)).floor() as f64,
            (height / f32::from(cell_height)).floor() as f64,
        );

        match &mut self.phase {
            Phase::Starting { folder } => {
                let folder = folder.clone();
                self.start_session(folder, cols, rows, cx);
            }
            Phase::Running(session) => {
                session.resize(cols, rows, f32::from(cell_width), f32::from(cell_height));
            }
            _ => {}
        }
    }

    fn session(&self) -> Option<&Session> {
        match &self.phase {
            Phase::Running(session) => Some(session),
            _ => None,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let keystroke = &event.keystroke;

        // ⌘ combinations are the app's (copy, paste, ⌘J, ⌘/); the shell never sees them.
        if keystroke.modifiers.platform {
            return;
        }

        let mode = *session.term.lock().mode();
        if let Some(bytes) = input::keystroke_to_bytes(keystroke, mode) {
            {
                let mut term = session.term.lock();
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            }
            session.write(&bytes);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        if let Some(text) = session.term.lock().selection_to_string()
            && !text.is_empty()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &Paste, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };

        let bracketed = session
            .term
            .lock()
            .mode()
            .contains(TermMode::BRACKETED_PASTE);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        if bracketed {
            session.write(b"\x1b[200~");
            session.write(text.replace('\x1b', "").as_bytes());
            session.write(b"\x1b[201~");
        } else {
            session.write(text.as_bytes());
        }
    }

    fn clear(&mut self, _: &Clear, _window: &mut Window, _cx: &mut Context<Self>) {
        if let Some(session) = self.session() {
            // Ctrl-L: the shell redraws its prompt at the top.
            session.write(b"\x0c");
        }
    }

    fn cell_at(&self, position: Point<Pixels>) -> Option<(GridPoint, Side)> {
        let session = self.session()?;
        let (cell_width, cell_height) = self.cell?;
        let local = position - self.grid_origin;
        let (cols, rows) = session.size();
        let x = (f32::from(local.x) / f32::from(cell_width)).max(0.0);
        let col = (x.floor() as usize).min(cols.saturating_sub(1) as usize);
        let row = ((f32::from(local.y) / f32::from(cell_height)).floor() as i32)
            .clamp(0, rows as i32 - 1);
        let side = if x.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        let offset = session.term.lock().grid().display_offset() as i32;

        Some((GridPoint::new(Line(row - offset), Column(col)), side))
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let Some((point, side)) = self.cell_at(event.position) else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };

        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        session.term.lock().selection = Some(Selection::new(kind, point, side));
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }

        let Some((point, side)) = self.cell_at(event.position) else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        if let Some(selection) = session.term.lock().selection.as_mut() {
            selection.update(point, side);
        }
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let Some((_, cell_height)) = self.cell else {
            return;
        };

        let delta = f32::from(event.delta.pixel_delta(cell_height).y);
        let lines = (delta / f32::from(cell_height)).round() as i32;
        if lines == 0 {
            return;
        }

        let mode = *session.term.lock().mode();
        if mode.contains(TermMode::ALT_SCREEN) && mode.contains(TermMode::ALTERNATE_SCROLL) {
            // Full-screen programs (less, vim) scroll by arrow keys.
            let key: &[u8] = if lines > 0 {
                if mode.contains(TermMode::APP_CURSOR) {
                    b"\x1bOA"
                } else {
                    b"\x1b[A"
                }
            } else if mode.contains(TermMode::APP_CURSOR) {
                b"\x1bOB"
            } else {
                b"\x1b[B"
            };
            for _ in 0..lines.unsigned_abs() {
                session.write(key);
            }
        } else {
            session.term.lock().scroll_display(Scroll::Delta(lines));
        }
        cx.notify();
    }

    fn paint_grid(&self, bounds: Bounds<Pixels>, focused: bool, window: &mut Window, cx: &mut App) {
        let palette = theme::palette(cx);
        window.paint_quad(fill(bounds, palette.background));

        let Some(session) = self.session() else {
            return;
        };
        let Some((cell_width, cell_height)) = self.cell else {
            return;
        };
        let term = session.term.lock();
        let content = term.renderable_content();
        let colors = colors::Colors::new(&palette, content.colors);
        let origin = self.grid_origin;
        let offset = content.display_offset as i32;
        let selection = content.selection;
        let base_font = font(MONO_FONT);
        let font_size = self.font_size;
        let cursor_shape = crate::settings::get(cx).terminal_cursor;

        let mut row_text = String::new();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut current_line = i32::MIN;
        let mut row_wide: Vec<(usize, char, Hsla)> = Vec::new();

        let flush = |line: i32,
                     text: &mut String,
                     runs: &mut Vec<TextRun>,
                     wide: &mut Vec<(usize, char, Hsla)>,
                     window: &mut Window,
                     cx: &mut App| {
            let y = origin.y + cell_height * (line + offset) as f32;
            if !text.is_empty() {
                let shaped = window.text_system().shape_line(
                    SharedString::from(std::mem::take(text)),
                    px(font_size),
                    runs,
                    Some(cell_width),
                );
                let _ = shaped.paint(
                    point(origin.x, y),
                    cell_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            for (col, ch, color) in wide.drain(..) {
                let text = SharedString::from(ch.to_string());
                let run = TextRun {
                    len: text.len(),
                    font: base_font.clone(),
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window
                    .text_system()
                    .shape_line(text, px(font_size), &[run], None);
                let _ = shaped.paint(
                    point(origin.x + cell_width * col as f32, y),
                    cell_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            runs.clear();
        };

        for indexed in content.display_iter {
            let line = indexed.point.line.0;
            let col = indexed.point.column.0;
            if line != current_line {
                if current_line != i32::MIN {
                    flush(
                        current_line,
                        &mut row_text,
                        &mut runs,
                        &mut row_wide,
                        window,
                        cx,
                    );
                }
                current_line = line;
            }

            let cell = indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }

            let mut fg = colors.resolve(cell.fg, cell.flags);
            let mut bg = colors.resolve_background(cell.bg);
            if cell.flags.contains(Flags::INVERSE) {
                let swapped_fg = bg.unwrap_or(palette.background);
                bg = Some(fg);
                fg = swapped_fg;
            }
            if selection.is_some_and(|range| range.contains(indexed.point)) {
                bg = Some(palette.selection);
                if !palette.dark {
                    fg = palette.foreground;
                }
            }
            if cell.flags.contains(Flags::HIDDEN) {
                fg = bg.unwrap_or(palette.background);
            }

            let x = origin.x + cell_width * col as f32;
            let y = origin.y + cell_height * (line + offset) as f32;
            let wide = cell.flags.contains(Flags::WIDE_CHAR);
            if let Some(bg) = bg {
                let width = if wide { cell_width * 2.0 } else { cell_width };
                window.paint_quad(fill(Bounds::new(point(x, y), size(width, cell_height)), bg));
            }

            // Every cell takes a character, so text columns line up with cells.
            let ch = if wide || cell.c == '\0' { ' ' } else { cell.c };
            if wide {
                row_wide.push((col, cell.c, fg));
            }
            // Pad any gap (a wide character's spacer) so the next cell lands on its column.
            let expected = row_text.chars().count();
            for _ in expected..col {
                push_char(
                    &mut row_text,
                    &mut runs,
                    ' ',
                    &base_font,
                    fg,
                    false,
                    false,
                    false,
                );
            }
            push_char(
                &mut row_text,
                &mut runs,
                ch,
                &base_font,
                fg,
                cell.flags.contains(Flags::BOLD),
                cell.flags.contains(Flags::ITALIC),
                cell.flags.intersects(Flags::ALL_UNDERLINES),
            );
        }
        if current_line != i32::MIN {
            flush(
                current_line,
                &mut row_text,
                &mut runs,
                &mut row_wide,
                window,
                cx,
            );
        }

        // The cursor: a block while the shell has focus, an outline otherwise.
        let cursor = content.cursor;
        if !matches!(
            cursor.shape,
            alacritty_terminal::vte::ansi::CursorShape::Hidden
        ) {
            let x = origin.x + cell_width * cursor.point.column.0 as f32;
            let y = origin.y + cell_height * (cursor.point.line.0 + offset) as f32;
            let bounds = Bounds::new(point(x, y), size(cell_width, cell_height));
            if focused {
                let thickness = px(2.);
                let shape = match cursor_shape {
                    CursorShape::Block => bounds,
                    CursorShape::Bar => Bounds::new(bounds.origin, size(thickness, cell_height)),
                    CursorShape::Underline => Bounds::new(
                        point(x, y + cell_height - thickness),
                        size(cell_width, thickness),
                    ),
                };
                let opacity = if cursor_shape == CursorShape::Block {
                    0.55
                } else {
                    0.9
                };
                window.paint_quad(fill(shape, palette.foreground.opacity(opacity)));
            } else {
                window.paint_quad(gpui::outline(
                    bounds,
                    palette.foreground.opacity(0.6),
                    gpui::BorderStyle::Solid,
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_char(
    text: &mut String,
    runs: &mut Vec<TextRun>,
    ch: char,
    base: &Font,
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
) {
    let len = ch.len_utf8();
    text.push(ch);

    let weight = if bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    };
    let style = if italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    let underline = underline.then_some(UnderlineStyle {
        thickness: px(1.0),
        color: Some(color),
        wavy: false,
    });

    if let Some(last) = runs.last_mut()
        && last.color == color
        && last.font.weight == weight
        && last.font.style == style
        && last.underline == underline
    {
        last.len += len;
        return;
    }

    runs.push(TextRun {
        len,
        font: Font {
            weight,
            style,
            ..base.clone()
        },
        color,
        background_color: None,
        underline,
        strikethrough: None,
    });
}

fn measure_cell(window: &mut Window, font_size: f32) -> (Pixels, Pixels) {
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(&font(MONO_FONT));
    let width = text_system
        .advance(font_id, px(font_size), 'm')
        .map(|advance| advance.width)
        .unwrap_or(px(font_size * 0.6));
    let height =
        text_system.ascent(font_id, px(font_size)) + text_system.descent(font_id, px(font_size));

    (width, (height * 1.15).round())
}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let entity = cx.entity();
        let focused = self.focus.is_focused(window);
        let label = self
            .folder_label()
            .map(|folder| SharedString::from(folder.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let failed = match &self.phase {
            Phase::Failed { message, .. } => Some(message.clone()),
            _ => None,
        };

        div()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.background)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::clear))
            .child(
                div()
                    .h(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .border_b_1()
                    .border_color(palette.border)
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.foreground)
                            .child("Terminal"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(MONO_FONT)
                            .text_size(px(11.))
                            .text_color(palette.muted_foreground)
                            .child(label),
                    )
                    .child(
                        div()
                            .id("close-terminal")
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .text_color(palette.muted_foreground)
                            .hover(|style| style.bg(palette.accent).text_color(palette.foreground))
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new("Close terminal (⌘J)")
                                    .build(window, cx)
                            })
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(TerminalEvent::CloseRequested)),
                            )
                            .child(
                                svg()
                                    .path(crate::assets::glyph("x"))
                                    .size(px(14.))
                                    .text_color(palette.muted_foreground),
                            ),
                    ),
            )
            .child(
                div()
                    .id("terminal-grid")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .cursor(gpui::CursorStyle::IBeam)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.selecting = false),
                    )
                    .on_scroll(cx.listener(Self::on_scroll))
                    .child({
                        let prepaint_entity = entity.clone();
                        canvas(
                            move |bounds, window, cx| {
                                prepaint_entity
                                    .update(cx, |this, cx| this.layout(bounds, window, cx));
                            },
                            move |bounds, _, window, cx| {
                                entity.update(cx, |this, cx| {
                                    this.paint_grid(bounds, focused, window, cx)
                                });
                            },
                        )
                        .size_full()
                    })
                    .when_some(failed, |this, message| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .px_4()
                                .bg(palette.background)
                                .text_size(px(12.))
                                .text_color(palette.muted_foreground)
                                .child(message),
                        )
                    }),
            )
    }
}
