//! Finder's search, as a palette over the folder that is open. Typing walks
//! the tree below it and matches stream in as they are found.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, ElementId, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render, ScrollStrategy,
    SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription, Task,
    UniformListScrollHandle, Window, div, img, px, svg, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use nufiles_core::{FileEntry, SearchBatch, SearchPhase, SearchRequest, SearchView};

use super::hint;
use crate::actions::{DialogClose, DialogConfirm, DialogConfirmAlternate, DialogDown, DialogUp};
use crate::assets::{file_icon, glyph};
use crate::theme::{MONO_FONT, palette};

/// Long enough to swallow a burst of keys, short enough to feel immediate.
const DEBOUNCE: Duration = Duration::from_millis(80);
const ROW_HEIGHT: f32 = 36.0;
const MAX_ROWS: usize = 9;

pub enum SearchEvent {
    Close,
    /// `open_with_app` is set by ⌘Enter and only means something for a file.
    Choose {
        entry: FileEntry,
        open_with_app: bool,
    },
}

impl EventEmitter<SearchEvent> for SearchPalette {}

pub struct SearchPalette {
    root: PathBuf,
    home: PathBuf,
    input: gpui::Entity<InputState>,
    view: SearchView,
    selected: usize,
    scroll: UniformListScrollHandle,
    cancel: Option<Arc<AtomicBool>>,
    walk: Option<Task<()>>,
    _subscription: Subscription,
}

impl SearchPalette {
    pub fn new(root: PathBuf, home: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search this folder"));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    this.set_query(query, cx);
                }
            });

        Self {
            root,
            home,
            input,
            view: SearchView::default(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            cancel: None,
            walk: None,
            _subscription: subscription,
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        let before = self.view.query.trim().to_string();
        self.view.set_query(query);
        let after = self.view.query.trim().to_string();
        if before == after {
            cx.notify();
            return;
        }

        // A new query stops the old walk on the keystroke, not after the debounce.
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.walk = None;
        self.selected = 0;

        if !after.is_empty() {
            self.start_walk(after, cx);
        }
        cx.notify();
    }

    fn start_walk(&mut self, query: String, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let root = self.root.clone();

        self.walk = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            if cancel.load(Ordering::Relaxed) {
                return;
            }

            let (sender, mut receiver) = futures::channel::mpsc::unbounded::<SearchBatch>();
            let walk_query = query.clone();
            let walk_cancel = cancel.clone();
            cx.background_spawn(async move {
                let request = SearchRequest::new(root, walk_query.clone());
                let mut emit = |hits| {
                    let _ = sender.unbounded_send(SearchBatch {
                        query: walk_query.clone(),
                        hits,
                        done: false,
                        truncated: false,
                    });
                };
                let summary = nufiles_core::search_tree(&request, &walk_cancel, &mut emit);
                if !walk_cancel.load(Ordering::Relaxed) {
                    let _ = sender.unbounded_send(SearchBatch {
                        query: walk_query,
                        hits: Vec::new(),
                        done: true,
                        truncated: summary.truncated,
                    });
                }
            })
            .detach();

            while let Some(batch) = receiver.next().await {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                // Coalesce whatever else arrived meanwhile into the same repaint.
                let mut batches = vec![batch];
                while let Ok(batch) = receiver.try_recv() {
                    batches.push(batch);
                }
                let alive = this.update(cx, |this, cx| {
                    for batch in batches {
                        this.view.apply_batch(batch);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
    }

    fn selected_entry(&self) -> Option<FileEntry> {
        self.view
            .hits
            .get(self.selected.min(self.view.hits.len().saturating_sub(1)))
            .map(|hit| hit.entry.clone())
    }

    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.view.hits.len();
        if count == 0 {
            return;
        }
        // The list loops, as cmdk's did.
        self.selected = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choose(&mut self, open_with_app: bool, cx: &mut Context<Self>) {
        if let Some(entry) = self.selected_entry() {
            cx.emit(SearchEvent::Choose {
                entry,
                open_with_app,
            });
        }
    }
}

impl Drop for SearchPalette {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Focusable for SearchPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for SearchPalette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let hits = self.view.hits.clone();
        let count = hits.len();
        let selected = self.selected.min(count.saturating_sub(1));
        let query = self.view.query.clone();
        let home = self.home.clone();

        let results = if count == 0 {
            div()
                .py_6()
                .flex()
                .justify_center()
                .text_size(px(13.))
                .text_color(palette.muted_foreground)
                .child(self.view.empty_message())
                .into_any_element()
        } else {
            let list = uniform_list(
                "search-results",
                count,
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|index| {
                            let hit = &hits[index];
                            let name = hit.entry.name.clone();
                            let highlight = nufiles_core::match_range(&name, &query);
                            let text =
                                StyledText::new(name).with_highlights(highlight.map(|range| {
                                    (
                                        range,
                                        HighlightStyle {
                                            background_color: Some(palette.match_highlight),
                                            ..Default::default()
                                        },
                                    )
                                }));
                            let folder = nufiles_core::display_path(
                                &nufiles_core::parent_path(&hit.entry.path),
                                Some(&home),
                            );
                            let active = index == selected;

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
                                .when(active, |row| row.bg(palette.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.selected = index;
                                    this.choose(false, cx);
                                }))
                                .child(
                                    img(file_icon(nufiles_core::file_icon_id(&hit.entry)))
                                        .size(px(16.))
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(text),
                                )
                                .child(
                                    div()
                                        .max_w(gpui::relative(0.5))
                                        .flex_shrink_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis_start()
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .text_color(palette.muted_foreground)
                                        .child(folder),
                                )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .p_1()
            .w_full()
            .h(px(ROW_HEIGHT * count.min(MAX_ROWS) as f32 + 8.));
            list.into_any_element()
        };

        div()
            .key_context("Dialog")
            .on_action(cx.listener(|this, _: &DialogUp, _, cx| this.move_by(-1, cx)))
            .on_action(cx.listener(|this, _: &DialogDown, _, cx| this.move_by(1, cx)))
            .on_action(cx.listener(|this, _: &DialogConfirm, _, cx| this.choose(false, cx)))
            .on_action(cx.listener(|this, _: &DialogConfirmAlternate, _, cx| this.choose(true, cx)))
            .on_action(cx.listener(|_, _: &DialogClose, _, cx| cx.emit(SearchEvent::Close)))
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
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(SharedString::from(self.view.status_text())),
                    )
                    .child(hint(&["↑", "↓"], "move", &palette))
                    .child(hint(&["↵"], "go to", &palette))
                    .child(hint(&["⌘↵"], "open", &palette))
                    .child(hint(&["esc"], "close", &palette)),
            )
            .when(
                self.view.phase == SearchPhase::Searching && count > 0,
                |this| this.font_weight(FontWeight::NORMAL),
            )
    }
}
