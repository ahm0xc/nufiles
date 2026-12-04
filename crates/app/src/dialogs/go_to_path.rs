//! Finder's Go to Folder: type any path, with the folders that match it listed
//! as you type. Relative paths start at the folder that was open.

use std::path::PathBuf;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, UniformListScrollHandle, Window, div,
    px, svg, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use nufiles_core::{PathCompletion, PathCompletionResult, PathTarget};

use super::hint;
use crate::actions::{DialogClose, DialogComplete, DialogConfirm, DialogDown, DialogUp};
use crate::assets::glyph;
use crate::theme::{MONO_FONT, palette};

const DELAY: Duration = Duration::from_millis(80);
const ROW_HEIGHT: f32 = 36.0;
const MAX_ROWS: usize = 9;

pub enum GoToPathEvent {
    Close,
    Go(PathTarget),
}

impl EventEmitter<GoToPathEvent> for GoToPath {}

pub struct GoToPath {
    base: PathBuf,
    home: PathBuf,
    input: Entity<InputState>,
    result: Option<PathCompletionResult>,
    selected: Option<usize>,
    /// Whether the highlight came from the arrow keys rather than the first match.
    navigated: bool,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
    /// Set while the dialog itself fills the field, so that edit is not a new search.
    filling: bool,
    pending: Option<Task<()>>,
    _subscription: Subscription,
}

impl GoToPath {
    pub fn new(base: PathBuf, home: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = nufiles_core::display_path(&base, Some(&home));
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Enter a path")
                .default_value(initial)
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });

        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                if !this.filling {
                    this.navigated = false;
                }
                this.error = None;
                this.complete(cx);
            }
        });

        let mut this = Self {
            base,
            home,
            input,
            result: None,
            selected: None,
            navigated: false,
            error: None,
            scroll: UniformListScrollHandle::new(),
            filling: false,
            pending: None,
            _subscription: subscription,
        };
        this.complete(cx);
        this
    }

    fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn entries(&self) -> &[PathCompletion] {
        self.result
            .as_ref()
            .map_or(&[], |result| result.entries.as_slice())
    }

    /// Waiting out a burst of keystrokes keeps one folder read per pause.
    fn complete(&mut self, cx: &mut Context<Self>) {
        let text = self.value(cx);
        let base = self.base.clone();
        let home = self.home.clone();

        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            let result = cx
                .background_spawn(async move { nufiles_core::complete_path(&text, &base, &home) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.result = Some(result);
                if !this.navigated {
                    this.selected = (!this.entries().is_empty()).then_some(0);
                } else if let Some(selected) = this.selected {
                    this.selected = Some(selected.min(this.entries().len().saturating_sub(1)));
                }
                cx.notify();
            });
        }));
    }

    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.entries().len();
        if count == 0 {
            return;
        }
        let current = self
            .selected
            .map_or(if delta > 0 { -1 } else { 0 }, |index| index as isize);
        let next = (current + delta).rem_euclid(count as isize) as usize;
        self.selected = Some(next);
        self.navigated = true;
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Fills in a suggestion, leaving the caret after a trailing slash.
    fn accept(&mut self, entry: PathCompletion, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!(
            "{}/",
            nufiles_core::display_path(&entry.path, Some(&self.home))
        );
        self.navigated = false;
        self.error = None;
        self.filling = true;
        self.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        self.filling = false;
    }

    fn complete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self
            .selected
            .and_then(|index| self.entries().get(index))
            .or_else(|| self.entries().first())
            .cloned();
        if let Some(entry) = entry {
            self.accept(entry, window, cx);
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .selected
            .and_then(|index| self.entries().get(index))
            .cloned();

        if self.navigated
            && let Some(entry) = selected
        {
            cx.emit(GoToPathEvent::Go(PathTarget {
                path: entry.path,
                kind: nufiles_core::EntryKind::Directory,
            }));
            return;
        }

        let text = self.value(cx);
        let target = if text.trim().is_empty() {
            self.base.to_string_lossy().into_owned()
        } else {
            text
        };
        match nufiles_core::resolve_path_target(&target, &self.base, &self.home) {
            Ok(target) => cx.emit(GoToPathEvent::Go(target)),
            // The typed path may only be a prefix while a match is highlighted,
            // so Enter still opens that match when the text itself names nothing.
            Err(_) if selected.is_some() => {
                let entry = selected.expect("checked above");
                cx.emit(GoToPathEvent::Go(PathTarget {
                    path: entry.path,
                    kind: nufiles_core::EntryKind::Directory,
                }));
            }
            Err(message) => {
                self.error = Some(message.into());
                cx.notify();
            }
        }
    }
}

impl Focusable for GoToPath {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for GoToPath {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let entries = self.entries().to_vec();
        let count = entries.len();
        let selected = self.selected;
        let home = self.home.clone();

        let results = if count == 0 {
            let message = match &self.result {
                None => "Looking for folders…",
                Some(result) if result.directory.is_none() => "Can’t read this folder.",
                Some(_) => "No matching folders.",
            };
            div()
                .py_6()
                .flex()
                .justify_center()
                .text_size(px(13.))
                .text_color(palette.muted_foreground)
                .child(message)
                .into_any_element()
        } else {
            uniform_list(
                "completions",
                count,
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|index| {
                            let entry = entries[index].clone();
                            let shown = nufiles_core::display_path(&entry.path, Some(&home));
                            div()
                                .id(ElementId::Integer(index as u64))
                                .h(px(ROW_HEIGHT))
                                .w_full()
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded_md()
                                .text_size(px(13.))
                                .when(selected == Some(index), |row| row.bg(palette.accent))
                                .on_click(cx.listener({
                                    let entry = entry.clone();
                                    move |this, _, window, cx| {
                                        this.accept(entry.clone(), window, cx)
                                    }
                                }))
                                .child(
                                    svg()
                                        .path(glyph("folder"))
                                        .size(px(16.))
                                        .flex_shrink_0()
                                        .text_color(palette.muted_foreground),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .max_w(gpui::relative(0.45))
                                        .flex_shrink_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis_start()
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .text_color(palette.muted_foreground)
                                        .child(shown),
                                )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .p_1()
            .w_full()
            .h(px(ROW_HEIGHT * count.min(MAX_ROWS) as f32 + 8.))
            .into_any_element()
        };

        div()
            .key_context("Dialog")
            .on_action(cx.listener(|this, _: &DialogUp, _, cx| this.move_by(-1, cx)))
            .on_action(cx.listener(|this, _: &DialogDown, _, cx| this.move_by(1, cx)))
            .on_action(cx.listener(|this, _: &DialogComplete, window, cx| {
                this.complete_selected(window, cx)
            }))
            .on_action(cx.listener(|this, _: &DialogConfirm, _, cx| this.submit(cx)))
            .on_action(cx.listener(|_, _: &DialogClose, _, cx| cx.emit(GoToPathEvent::Close)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(palette.border)
                    .px(px(14.))
                    .child(
                        svg()
                            .path(glyph("search"))
                            .size(px(16.))
                            .flex_shrink_0()
                            .text_color(palette.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(44.))
                            .flex()
                            .items_center()
                            .child(Input::new(&self.input).appearance(false).text_size(px(14.))),
                    ),
            )
            .child(results)
            .when_some(self.error.clone(), |dialog, error| {
                dialog.child(
                    div()
                        .border_t_1()
                        .border_color(palette.border)
                        .px(px(14.))
                        .py_2()
                        .text_size(px(12.))
                        .text_color(palette.destructive)
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_t_1()
                    .border_color(palette.border)
                    .px(px(14.))
                    .py_2()
                    .text_size(px(11.))
                    .text_color(palette.muted_foreground)
                    .child(hint(&["↑", "↓"], "move", &palette))
                    .child(hint(&["Tab"], "complete", &palette))
                    .child(hint(&["↵"], "open", &palette))
                    .child(div().flex_1())
                    .child(hint(&["esc"], "cancel", &palette)),
            )
    }
}
