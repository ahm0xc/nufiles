//! How the workspace draws: the sidebar, the title bar, the file list with
//! its header, the terminal split, the footer and whichever dialog is up.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, CursorStyle, ElementId, ExternalPaths,
    FontWeight, Hsla, Image, ImageSource, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, StyledImage as _, Window, deferred, div, img, px, svg,
    uniform_list,
};
use gpui_component::input::Input;
use nufiles_core::{
    BrowserState, ColumnKey, Columns, FavoriteKind, FileEntry, LocationKind, SortDirection, SortKey,
};

use super::{Overlay, PARENT_ROW, Workspace};
use crate::assets::{file_icon, glyph};
use crate::theme::{MONO_FONT, Palette, palette};

const TITLE_BAR_HEIGHT: f32 = 44.0;
const SIDEBAR_WIDTH: f32 = 240.0;
const TERMINAL_MIN: f32 = 140.0;
const FILES_MIN: f32 = 200.0;

/// A dragged sidebar row, carried so a drop can reorder it.
#[derive(Clone)]
pub struct FavoriteDrag {
    path: PathBuf,
    label: SharedString,
}

impl Render for FavoriteDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(palette.sidebar_accent)
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(self.label.clone())
    }
}

/// The footer's note about a new release, and whether it is ready to install.
fn update_label(cx: &App) -> Option<(SharedString, bool)> {
    use crate::updater::Status;

    let updater = crate::updater::get(cx);
    let status = updater.status();
    let version = &status.manifest()?.version;
    Some(match status {
        Status::Available(_) => (format!("Update {version} available").into(), false),
        Status::Downloading { .. } => (
            format!("Downloading {version} · {}%", status.percent().unwrap_or(0)).into(),
            false,
        ),
        Status::Ready { .. } if updater.install_blocker().is_none() => {
            (format!("Relaunch to update to {version}").into(), true)
        }
        Status::Ready { .. } => (format!("Update {version} available").into(), false),
        Status::Installing(_) => ("Installing update…".into(), true),
        _ => return None,
    })
}

fn column_width(key: ColumnKey) -> Option<Pixels> {
    match key {
        ColumnKey::Name => None,
        ColumnKey::Size => Some(px(96.)),
        ColumnKey::Modified | ColumnKey::Created => Some(px(160.)),
        ColumnKey::Kind => Some(px(112.)),
    }
}

fn column_of(key: SortKey) -> ColumnKey {
    match key {
        SortKey::Name => ColumnKey::Name,
        SortKey::Size => ColumnKey::Size,
        SortKey::Modified => ColumnKey::Modified,
        SortKey::Created => ColumnKey::Created,
        SortKey::Kind => ColumnKey::Kind,
    }
}

fn sort_key_of(key: ColumnKey) -> SortKey {
    match key {
        ColumnKey::Name => SortKey::Name,
        ColumnKey::Size => SortKey::Size,
        ColumnKey::Modified => SortKey::Modified,
        ColumnKey::Created => SortKey::Created,
        ColumnKey::Kind => SortKey::Kind,
    }
}

fn visible_columns(columns: Columns) -> Vec<ColumnKey> {
    ColumnKey::ALL
        .into_iter()
        .filter(|key| columns.get(*key))
        .collect()
}

#[derive(Clone, Copy)]
enum Shape {
    Single,
    First,
    Middle,
    Last,
}

fn glyph_icon(name: &str, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(glyph(name))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

fn keycap(label: &'static str, palette: &Palette) -> impl IntoElement {
    div()
        .h(px(18.))
        .min_w(px(18.))
        .px_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.card)
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.muted_foreground)
        .child(label)
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

struct RowContext {
    columns: Vec<ColumnKey>,
    selected: HashSet<PathBuf>,
    cut: HashSet<PathBuf>,
    renaming: Option<PathBuf>,
    active: Option<PathBuf>,
    palette: Palette,
}

impl Workspace {
    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let active = self.current_path();
        let disabled = self.is_renaming();
        let favorites = self.store.favorites().to_vec();
        // The indicator belongs to a drag in progress; one that ended without
        // dropping here (or was cancelled) must not linger into the next.
        if !cx.has_active_drag() {
            self.favorite_drop = None;
        }
        let drop = self.favorite_drop;
        let count = favorites.len();

        let row = |id: ElementId, icon: &'static str, label: SharedString, is_active: bool| {
            div()
                .id(id)
                .h(px(32.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded_md()
                .px_2()
                .text_size(px(13.))
                .text_color(if is_active {
                    palette.foreground
                } else {
                    palette.sidebar_foreground
                })
                .when(is_active, |row| row.bg(palette.sidebar_accent))
                .when(!is_active, |row| {
                    row.hover(|style| {
                        style
                            .bg(palette.sidebar_accent.opacity(0.6))
                            .text_color(palette.foreground)
                    })
                })
                .child(glyph_icon(
                    icon,
                    16.,
                    if is_active {
                        palette.foreground
                    } else {
                        palette.sidebar_foreground
                    },
                ))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
        };

        let slot = move |active: bool| {
            div()
                .h(px(2.))
                .flex_shrink_0()
                .rounded_full()
                .when(active, |slot| slot.bg(palette.primary))
        };

        let header = |label: &'static str| {
            div()
                .flex_shrink_0()
                .px_2()
                .pt_5()
                .pb(px(6.))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.muted_foreground)
                .child(label)
        };

        let mut favorites_group = div().id("favorites").flex().flex_col();
        for (index, favorite) in favorites.into_iter().enumerate() {
            let icon = match favorite.kind {
                FavoriteKind::Home => "house",
                FavoriteKind::Documents | FavoriteKind::Folder => "folder",
                FavoriteKind::Downloads => "download",
                FavoriteKind::Applications => "app-window",
                FavoriteKind::Desktop => "monitor",
                FavoriteKind::Movies => "film",
            };
            let path = favorite.path.clone();
            let label = SharedString::from(favorite.label.clone());
            let drag = FavoriteDrag {
                path: path.clone(),
                label: label.clone(),
            };

            favorites_group = favorites_group.child(slot(drop == Some(index))).child(
                row(
                    ElementId::Name(format!("favorite-{index}").into()),
                    icon,
                    label,
                    active == favorite.path,
                )
                .when(!disabled, |row| {
                    row.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                })
                .on_drag_move::<FavoriteDrag>(cx.listener(
                    move |this, event: &gpui::DragMoveEvent<FavoriteDrag>, _, cx| {
                        this.update_favorite_drop(index, event.bounds, event.event.position, cx);
                    },
                ))
                .on_drag_move::<ExternalPaths>(cx.listener(
                    move |this, event: &gpui::DragMoveEvent<ExternalPaths>, _, cx| {
                        this.update_favorite_drop(index, event.bounds, event.event.position, cx);
                    },
                ))
                .on_click(cx.listener({
                    let path = path.clone();
                    move |this, _: &ClickEvent, _, cx| this.open_sidebar_path(path.clone(), cx)
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.show_favorite_menu(path.clone(), event.position, window, cx);
                    }),
                ),
            );
        }
        favorites_group = favorites_group
            .child(slot(drop == Some(count)))
            // Room under the rows so a drop that misses the folder still adds it.
            .child(
                div()
                    .id("favorites-end")
                    .h_2()
                    .flex_shrink_0()
                    .on_drag_move::<ExternalPaths>(cx.listener(
                        move |this, event: &gpui::DragMoveEvent<ExternalPaths>, _, cx| {
                            this.update_favorite_drop_end(
                                count,
                                event.bounds,
                                event.event.position,
                                cx,
                            );
                        },
                    ))
                    .on_drag_move::<FavoriteDrag>(cx.listener(
                        move |this, event: &gpui::DragMoveEvent<FavoriteDrag>, _, cx| {
                            this.update_favorite_drop_end(
                                count,
                                event.bounds,
                                event.event.position,
                                cx,
                            );
                        },
                    )),
            )
            .on_drop(cx.listener(|this, drag: &FavoriteDrag, _, cx| {
                let index = this.favorite_drop.take().unwrap_or(usize::MAX);
                this.move_favorite(
                    drag.path.clone(),
                    index.min(this.store.favorites().len()),
                    cx,
                );
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let index = this
                    .favorite_drop
                    .take()
                    .unwrap_or(this.store.favorites().len());
                this.add_favorites(paths.paths().to_vec(), index, cx);
            }));

        let mut locations_group = div().flex().flex_col().gap(px(2.));
        for (index, location) in self.locations.clone().into_iter().enumerate() {
            let icon = match location.kind {
                LocationKind::ICloud => "cloud",
                LocationKind::Volume => "hard-drive",
            };
            let path = location.path.clone();
            let is_active = active == location.path;
            let eject = location.ejectable.then(|| {
                let path = path.clone();
                div()
                    .id(ElementId::Name(format!("eject-{index}").into()))
                    .ml_auto()
                    .size(px(20.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .hover(|style| style.bg(palette.sidebar_accent))
                    .tooltip({
                        let tip =
                            SharedString::from(format!("Eject \u{201c}{}\u{201d}", location.label));
                        move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                        }
                    })
                    .child(glyph_icon(
                        "eject",
                        13.,
                        if is_active {
                            palette.foreground
                        } else {
                            palette.muted_foreground
                        },
                    ))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.eject_volume(path.clone(), cx);
                    }))
            });
            locations_group = locations_group.child(
                row(
                    ElementId::Name(format!("location-{index}").into()),
                    icon,
                    location.label.clone().into(),
                    is_active,
                )
                .children(eject)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open_sidebar_path(path.clone(), cx)
                })),
            );
        }

        div()
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(palette.sidebar_border)
            .bg(palette.sidebar)
            .child(self.drag_strip("sidebar-drag", cx))
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .pt_1()
                    .pb_2()
                    .when(disabled, |nav| nav.opacity(0.6))
                    .on_drag_move::<ExternalPaths>(cx.listener(|_, _, _, _| {}))
                    .child(header("Favorites"))
                    .child(favorites_group)
                    .child(header("Locations"))
                    .child(locations_group)
                    .child(
                        div()
                            .id("sidebar-empty")
                            .flex_1()
                            .min_h(px(40.))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                    this.show_sidebar_menu(event.position, window, cx)
                                }),
                            ),
                    ),
            )
    }

    fn update_favorite_drop(
        &mut self,
        index: usize,
        bounds: gpui::Bounds<Pixels>,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.is_renaming() || !bounds.contains(&position) {
            return;
        }
        let middle = bounds.origin.y + bounds.size.height / 2.;
        let slot = if position.y < middle {
            index
        } else {
            index + 1
        };
        self.set_favorite_drop(Some(slot), cx);
    }

    /// The strip under the last row: hovering it drops after the final favorite.
    /// A drag-move listener fires wherever the pointer is, so it has to check.
    fn update_favorite_drop_end(
        &mut self,
        count: usize,
        bounds: gpui::Bounds<Pixels>,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_renaming() && bounds.contains(&position) {
            self.set_favorite_drop(Some(count), cx);
        }
    }

    fn set_favorite_drop(&mut self, slot: Option<usize>, cx: &mut Context<Self>) {
        if self.favorite_drop != slot {
            self.favorite_drop = slot;
            cx.notify();
        }
    }

    /// An empty strip that moves the window, as the macOS title bar would.
    fn drag_strip(&self, id: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id(id)
            .h(px(TITLE_BAR_HEIGHT))
            .flex_shrink_0()
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
    }

    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let path = self.current_path();
        let name = if path.as_os_str().is_empty() {
            String::new()
        } else if path == self.home {
            "Home".to_string()
        } else {
            folder_name(&path)
        };

        let button = |id: &'static str, icon: &'static str, enabled: bool, tip: &'static str| {
            div()
                .id(id)
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .when(enabled, |button| {
                    button.hover(|style| style.bg(palette.accent))
                })
                .when(!enabled, |button| button.opacity(0.35))
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip).build(window, cx)
                })
                .child(glyph_icon(icon, 16., palette.muted_foreground))
        };

        div()
            .id("title-bar")
            .h(px(TITLE_BAR_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .pr_2()
            .pl(px(if self.sidebar_visible { 8. } else { 96. }))
            .border_b_1()
            .border_color(palette.border)
            .bg(palette.background)
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                button(
                    "back",
                    "chevron-left",
                    self.history.can_go_back(),
                    "Back (⌘[)",
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    window.dispatch_action(Box::new(crate::actions::GoBack), cx);
                    let _ = this;
                })),
            )
            .child(
                button(
                    "forward",
                    "chevron-right",
                    self.history.can_go_forward(),
                    "Forward (⌘])",
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|_, _, window, cx| {
                    window.dispatch_action(Box::new(crate::actions::GoForward), cx);
                })),
            )
            .child(
                div()
                    .ml(px(6.))
                    .px_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.foreground)
                    .child(name),
            )
    }

    fn render_header(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let columns = visible_columns(self.store.columns());
        let sort = self
            .listing()
            .map(|listing| listing.sort)
            .unwrap_or_default();

        let mut grid = div().h(px(32.)).flex().items_center().gap_3().px_4();
        for key in columns {
            let active = column_of(sort.key) == key;
            let label = key.label();
            let mut cell = div()
                .id(ElementId::Name(format!("sort-{label}").into()))
                .flex()
                .items_center()
                .gap(px(2.))
                .min_w_0()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active {
                    palette.foreground
                } else {
                    palette.muted_foreground
                })
                .hover(|style| style.text_color(palette.foreground))
                .on_click(cx.listener(move |this, _, _, cx| this.change_sort(sort_key_of(key), cx)))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .when(active, |cell| {
                    let icon = if sort.direction == SortDirection::Ascending {
                        "chevron-up"
                    } else {
                        "chevron-down"
                    };
                    cell.child(glyph_icon(icon, 12., palette.foreground))
                });
            cell = match column_width(key) {
                Some(width) => cell.w(width).flex_shrink_0(),
                None => cell.flex_1(),
            };
            if key == ColumnKey::Size {
                cell = cell.justify_end();
            }
            grid = grid.child(cell);
        }

        div()
            .id("list-header")
            .flex_shrink_0()
            .border_b_1()
            .border_color(palette.border)
            .px_2()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.show_column_menu(event.position, window, cx);
                }),
            )
            .child(grid)
    }

    fn row_context(&self, cx: &App) -> RowContext {
        let selection = self.selection().cloned().or_else(|| {
            self.retained
                .as_ref()
                .map(|(_, selection)| selection.clone())
        });
        RowContext {
            columns: visible_columns(self.store.columns()),
            selected: selection
                .as_ref()
                .map(|selection| selection.paths.iter().cloned().collect())
                .unwrap_or_default(),
            cut: self.cut_paths.clone(),
            renaming: match &self.state {
                BrowserState::Renaming { entry, .. } => Some(entry.path.clone()),
                _ => None,
            },
            active: selection.and_then(|selection| selection.active),
            palette: palette(cx),
        }
    }

    fn render_row(
        &mut self,
        index: usize,
        entry: Option<&FileEntry>,
        shape: Shape,
        ctx: &RowContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = ctx.palette;
        let path = entry.map_or_else(|| PathBuf::from(PARENT_ROW), |entry| entry.path.clone());
        let selected = ctx.selected.contains(&path);
        let renaming = ctx.renaming.as_ref() == Some(&path);
        let highlighted = selected && !renaming;
        let secondary = if highlighted {
            palette.primary_foreground
        } else {
            palette.muted_foreground
        };
        let dimmed = entry
            .is_some_and(|entry| (ctx.cut.contains(&entry.path) || entry.is_hidden()) && !renaming);

        let rounding = |row: gpui::Stateful<gpui::Div>| match shape {
            Shape::Single => row.rounded_md(),
            Shape::First => row.rounded_t_md(),
            Shape::Middle => row,
            Shape::Last => row.rounded_b_md(),
        };

        // The icon: a Quick Look thumbnail once one exists, the file-type icon until then.
        let thumbnail: Option<Arc<Image>> = entry.and_then(|entry| self.thumbnail(entry, cx));
        let icon: AnyElement = match (thumbnail, entry) {
            (Some(image), _) => img(ImageSource::Image(image))
                .max_w(px(28.))
                .max_h(px(28.))
                .object_fit(ObjectFit::Contain)
                .rounded(px(3.))
                .into_any_element(),
            (None, entry) => {
                let id = entry.map_or("folder", nufiles_core::file_icon_id);
                let is_folder = entry.is_none_or(|entry| entry.is_dir() && !entry.is_app_bundle());
                if highlighted && is_folder {
                    // A selected folder icon turns white, like the rest of the row.
                    svg()
                        .path(file_icon(id))
                        .size(px(18.))
                        .flex_shrink_0()
                        .text_color(palette.primary_foreground)
                        .into_any_element()
                } else {
                    img(file_icon(id))
                        .size(px(18.))
                        .flex_shrink_0()
                        .into_any_element()
                }
            }
        };

        let name: AnyElement = match (&self.rename, renaming) {
            (Some(rename), true) => div()
                .key_context("RenameField")
                .flex_1()
                .min_w_0()
                .child(
                    Input::new(&rename.input)
                        .h(px(24.))
                        .text_size(px(13.))
                        .appearance(true)
                        .focus_bordered(true),
                )
                .into_any_element(),
            _ => div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(entry.map_or_else(
                    || SharedString::from(".."),
                    |entry| SharedString::from(entry.name.clone()),
                ))
                .into_any_element(),
        };

        let mut grid = div()
            .id(ElementId::Name(format!("row-{index}").into()))
            .h(px(crate::settings::get(cx).density.row_height()))
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .text_size(px(13.))
            .text_color(if highlighted {
                palette.primary_foreground
            } else {
                palette.foreground
            })
            .when(highlighted, |row| row.bg(palette.primary))
            .when(renaming, |row| row.bg(palette.muted).rounded_md())
            .when(dimmed, |row| row.opacity(0.6))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(28.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon),
                    )
                    .child(name),
            );
        if highlighted {
            grid = rounding(grid);
        } else {
            grid = grid.rounded_md();
        }

        for key in ctx
            .columns
            .iter()
            .copied()
            .filter(|key| *key != ColumnKey::Name)
        {
            let text: SharedString = match (entry, key) {
                (None, ColumnKey::Size) => "--".into(),
                (None, ColumnKey::Kind) => "Folder".into(),
                (None, _) => "".into(),
                (Some(entry), ColumnKey::Size) => {
                    nufiles_core::format_size(entry.size_bytes).into()
                }
                (Some(entry), ColumnKey::Modified) => {
                    nufiles_core::format_date(entry.modified_ms).into()
                }
                (Some(entry), ColumnKey::Created) => {
                    nufiles_core::format_date(entry.created_ms).into()
                }
                (Some(entry), ColumnKey::Kind) => entry.kind_label().into(),
                (Some(_), ColumnKey::Name) => "".into(),
            };
            let mut cell = div()
                .w(column_width(key).unwrap_or(px(100.)))
                .flex_shrink_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(secondary)
                .child(text);
            if key == ColumnKey::Size {
                cell = cell.flex().justify_end();
            }
            grid = grid.child(cell);
        }

        let row_path = path.clone();
        let entry_for_open = entry.cloned();
        let is_active = ctx.active.as_ref() == Some(&path);

        div()
            .px_2()
            .child(
                grid.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if event.click_count() >= 2 {
                        match &entry_for_open {
                            Some(entry) => this.open_entry(entry.clone(), cx),
                            None => this.go_up(cx),
                        }
                        return;
                    }
                    if this.is_renaming() {
                        return;
                    }
                    let modifiers = event.modifiers();
                    this.select_row(row_path.clone(), modifiers.shift, modifiers.platform, cx);
                }))
                .when(entry.is_some() && !renaming, |row| {
                    let menu_path = path.clone();
                    let drag_path = path.clone();
                    row.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if this.is_renaming() {
                                return;
                            }
                            let selected = this
                                .selection()
                                .is_some_and(|selection| selection.paths.contains(&menu_path));
                            if !selected {
                                this.select_row(menu_path.clone(), false, false, cx);
                            }
                            let entries = this.selected_entries();
                            this.show_entry_menu(entries, event.position, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.begin_drag_candidate(drag_path.clone(), event.position);
                        }),
                    )
                })
                .when(is_active, |row| {
                    row.on_mouse_move(cx.listener(|_, _: &MouseMoveEvent, _, _| {}))
                }),
            )
            .when(is_active, |row| {
                // Remembered so ⌘↵ opens its menu under the active row.
                let entity = cx.entity();
                row.child(
                    gpui::canvas(
                        move |bounds, _, cx| {
                            entity.update(cx, |this, _| {
                                this.active_row_origin = Some(gpui::point(
                                    bounds.origin.x + px(24.),
                                    bounds.origin.y + bounds.size.height,
                                ));
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .relative()
            })
            .into_any_element()
    }

    fn render_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = palette(cx);
        let (listing, loading) = match (&self.state, &self.retained) {
            (
                BrowserState::Browsing { listing, .. } | BrowserState::Renaming { listing, .. },
                _,
            ) => (Some(listing.clone()), false),
            (BrowserState::Loading { .. }, Some((listing, _))) => (Some(listing.clone()), true),
            _ => (None, false),
        };

        let Some(listing) = listing else {
            return match &self.state {
                BrowserState::Error { error, path } => self
                    .render_error(error.message.clone(), path.clone(), cx)
                    .into_any_element(),
                _ => div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(palette.muted_foreground)
                    .child("Loading…")
                    .into_any_element(),
            };
        };

        let show_parent = self.shows_parent_row(&listing.path);
        let empty = listing.entries.is_empty();
        let header = self.render_header(cx);

        if empty && !show_parent {
            return div()
                .id("empty-folder")
                .flex_1()
                .flex()
                .flex_col()
                .min_h_0()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        this.show_background_menu(event.position, window, cx)
                    }),
                )
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_4()
                        .px_8()
                        .pb_10()
                        .child(img(file_icon("folder")).size(px(56.)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.foreground)
                                        .child("This folder is empty"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(palette.muted_foreground)
                                        .child("Files and folders you add will show up here"),
                                ),
                        ),
                )
                .into_any_element();
        }

        let offset = usize::from(show_parent);
        let row_count = listing.entries.len() + offset;
        let entries = Arc::new(listing.entries);

        let list = uniform_list(
            "files",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let ctx = this.row_context(cx);
                let path_at = |index: usize| -> Option<PathBuf> {
                    if index < offset {
                        Some(PathBuf::from(PARENT_ROW))
                    } else {
                        entries.get(index - offset).map(|entry| entry.path.clone())
                    }
                };
                let selected_at = |index: Option<usize>| {
                    index
                        .and_then(path_at)
                        .is_some_and(|path| ctx.selected.contains(&path))
                };

                range
                    .map(|index| {
                        let before = selected_at(index.checked_sub(1));
                        let after = selected_at(Some(index + 1));
                        let shape = match (before, after) {
                            (true, true) => Shape::Middle,
                            (true, false) => Shape::Last,
                            (false, true) => Shape::First,
                            (false, false) => Shape::Single,
                        };
                        let entry = if index < offset {
                            None
                        } else {
                            entries.get(index - offset)
                        };
                        this.render_row(index, entry, shape, &ctx, cx)
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.list_scroll)
        .py_1()
        .flex_grow(1.)
        .when(loading, |list| list.opacity(0.6));

        div()
            .id("file-list")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.show_background_menu(event.position, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    this.drag_moved(event.position, window, cx);
                } else {
                    this.end_drag_candidate();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.end_drag_candidate()),
            )
            .child(header)
            .child(list)
            .when(empty, |list| {
                list.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_8()
                        .pb_10()
                        .text_size(px(12.))
                        .text_color(palette.muted_foreground)
                        .child("No files in this folder"),
                )
            })
            .into_any_element()
    }

    fn render_error(
        &mut self,
        message: String,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let can_go_up = nufiles_core::parent_path(&path) != path;

        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .px_8()
            .pb_10()
            .child(
                div()
                    .size(px(44.))
                    .rounded_full()
                    .bg(palette.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph_icon("folder-x", 20., palette.muted_foreground)),
            )
            .child(
                div()
                    .max_w(px(384.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.foreground)
                            .child("Can’t open this folder"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted_foreground)
                            .text_center()
                            .child(message),
                    ),
            )
            .when(can_go_up, |view| {
                view.child(
                    div()
                        .id("go-up")
                        .h(px(32.))
                        .px_3()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.card)
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.foreground)
                        .hover(|style| style.bg(palette.accent))
                        .on_click(cx.listener(|this, _, _, cx| this.go_up(cx)))
                        .child("Go up one level"),
                )
            })
    }

    fn render_footer(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let error = match &self.state {
            BrowserState::Renaming {
                error: Some(error), ..
            } => Some(SharedString::from(error.clone())),
            _ => self.notice.clone(),
        };
        let path = nufiles_core::display_path(&self.current_path(), Some(&self.home));
        let loading = matches!(self.state, BrowserState::Loading { .. });
        let update = update_label(cx);

        div()
            .h(px(36.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .border_t_1()
            .border_color(palette.border)
            .bg(palette.background)
            .font_family(MONO_FONT)
            .text_size(px(11.))
            .text_color(palette.muted_foreground)
            .child(match error {
                Some(error) => div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(palette.destructive)
                    .child(error),
                None => div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .child(path),
            })
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .font_family(crate::theme::UI_FONT)
                    .child(keycap("⌘/", &palette))
                    .child("Shortcuts"),
            )
            .when(loading, |footer| {
                footer.child(div().flex_shrink_0().child("Loading…"))
            })
            .when_some(update, |footer, (label, ready)| {
                footer.child(
                    div()
                        .id("footer-update")
                        .flex_shrink_0()
                        .h(px(22.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .rounded_md()
                        .font_family(crate::theme::UI_FONT)
                        .text_color(palette.primary)
                        .when(ready, |pill| {
                            pill.bg(palette.primary)
                                .text_color(palette.primary_foreground)
                        })
                        .hover(|style| style.opacity(0.85))
                        .cursor_pointer()
                        .child(
                            svg()
                                .path(glyph("download"))
                                .size(px(12.))
                                .text_color(if ready {
                                    palette.primary_foreground
                                } else {
                                    palette.primary
                                }),
                        )
                        .child(label)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_update_dialog(window, cx)),
                        ),
                )
            })
    }

    fn render_split(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let open = self.split.open;
        let viewport = window.viewport_size().height;
        let max = (viewport - px(TITLE_BAR_HEIGHT + 36.)) * 0.7;
        let height = self
            .split
            .height
            .clamp(px(TERMINAL_MIN), max.max(px(TERMINAL_MIN)));
        let list = self.render_list(cx);

        div()
            .id("split")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(self.split.dragging, |split| {
                split
                    .cursor(CursorStyle::ResizeUpDown)
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            this.split.dragging = false;
                            cx.notify();
                            return;
                        }
                        let bottom = window.viewport_size().height - px(36.);
                        let height = bottom - event.position.y;
                        if height < px(TERMINAL_MIN / 2.) {
                            // Dragged past half its minimum: the terminal folds away.
                            if this.split.open {
                                this.split.open = false;
                                window.focus(&this.list_focus, cx);
                            }
                        } else {
                            let top = px(TITLE_BAR_HEIGHT + FILES_MIN);
                            let limit = (bottom - top).max(px(TERMINAL_MIN));
                            this.split.height = height.clamp(px(TERMINAL_MIN), limit);
                            if !this.split.open {
                                this.split.open = true;
                                let folder = this.base_directory();
                                this.terminal
                                    .update(cx, |terminal, cx| terminal.open(&folder, window, cx));
                            }
                        }
                        cx.notify();
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.split.dragging = false;
                            cx.notify();
                        }),
                    )
            })
            .child({
                // Only the list pane is "FileList": the terminal and the rename
                // field below it must get arrows, Space and Return themselves.
                let pane = div()
                    .id("list-pane")
                    .when(!self.is_renaming() && !self.dialog_open(), |pane| {
                        pane.key_context("FileList")
                    })
                    .track_focus(&self.list_focus)
                    .flex_1()
                    .min_h(px(FILES_MIN))
                    .flex()
                    .flex_col()
                    .on_key_down(cx.listener(Self::on_list_key_down))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            if !this.is_renaming() {
                                window.focus(&this.list_focus, cx);
                            }
                        }),
                    )
                    .child(list);
                self.register_list_actions(pane, cx)
            })
            .child(
                // A 1px line with a 6px grab area, faded in on hover while the terminal is closed.
                div()
                    .id("split-handle")
                    .h(px(6.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .cursor(CursorStyle::ResizeUpDown)
                    .when(!open, |handle| {
                        handle.opacity(0.).hover(|style| style.opacity(1.))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.split.dragging = true;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(div().h(px(1.)).w_full().bg(palette.border)),
            )
            .when(open, |split| {
                split.child(
                    div()
                        .h(height)
                        .flex_shrink_0()
                        .overflow_hidden()
                        .child(self.terminal.clone()),
                )
            })
    }

    fn render_permission_dialog(
        &mut self,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let name = folder_name(&path);
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(32.))
                .px_3()
                .flex()
                .items_center()
                .rounded_md()
                .text_size(px(13.))
                .child(label)
        };

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_8()
            .bg(palette.scrim)
            .occlude()
            .child(
                div()
                    .w_full()
                    .max_w(px(440.))
                    .rounded_2xl()
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.card)
                    .p_6()
                    .shadow_2xl()
                    .child(div().text_size(px(15.)).font_weight(FontWeight::MEDIUM).text_color(palette.foreground).child(format!("Allow access to “{name}”?")))
                    .child(div().mt_2().text_size(px(13.)).line_height(px(20.)).text_color(palette.muted_foreground).child(
                        "macOS blocked NuFiles from opening this folder. Open System Settings → Privacy & Security → Files and Folders, allow access, then try again.",
                    ))
                    .child(div().mt_3().text_size(px(12.)).line_height(px(20.)).text_color(palette.muted_foreground).child(
                        "If NuFiles isn’t listed, allow the app that launched it, such as your terminal. You may need to restart NuFiles after granting access.",
                    ))
                    .child(
                        div()
                            .mt_6()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                button("not-now", "Not now")
                                    .text_color(palette.muted_foreground)
                                    .hover(|style| style.text_color(palette.foreground))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.permission_dismissed = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("try-again", "Try again")
                                    .border_1()
                                    .border_color(palette.border)
                                    .bg(palette.card)
                                    .text_color(palette.foreground)
                                    .hover(|style| style.bg(palette.accent))
                                    .on_click(cx.listener({
                                        let path = path.clone();
                                        move |this, _, _, cx| this.load(path.clone(), None, cx)
                                    })),
                            )
                            .child(
                                button("open-settings", "Open System Settings")
                                    .bg(palette.primary)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.primary_foreground)
                                    .hover(|style| style.opacity(0.9))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_platform(cx, crate::platform::open_permission_settings);
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let permission = self.permission_dialog();
        let title_bar = self.render_title_bar(cx);
        let split = self.render_split(window, cx);
        let footer = self.render_footer(cx);
        let sidebar = self.sidebar_visible.then(|| self.render_sidebar(cx));

        let overlay: Option<AnyElement> = match &self.overlay {
            Overlay::None => None,
            Overlay::Search(palette_view) => Some(crate::dialogs::frame(
                palette_view.clone().into_any_element(),
                600.,
                cx,
            )),
            Overlay::GoToPath(dialog) => Some(crate::dialogs::frame(
                dialog.clone().into_any_element(),
                560.,
                cx,
            )),
            Overlay::Shortcuts => Some(crate::dialogs::frame(
                crate::dialogs::shortcuts::render(&palette).into_any_element(),
                640.,
                cx,
            )),
            Overlay::Update(dialog) => Some(crate::dialogs::frame(
                dialog.clone().into_any_element(),
                520.,
                cx,
            )),
        };

        let root = div()
            .id("workspace")
            .key_context("Workspace")
            .size_full()
            .relative()
            .flex()
            .bg(palette.background)
            .text_color(palette.foreground)
            .font_family(crate::theme::UI_FONT);
        let root = self.register_actions(root, cx);

        let main = div()
            .id("main")
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(title_bar)
            .child(split)
            .child(footer);

        root.when_some(sidebar, |root, sidebar| root.child(sidebar))
            .child(main)
            .when_some(permission, |root, path| {
                root.child(self.render_permission_dialog(path, cx))
            })
            .when_some(overlay, |root, overlay| {
                root.child(
                    deferred(
                        div()
                            .id("overlay")
                            .absolute()
                            .inset_0()
                            .child(overlay)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                            ),
                    )
                    .with_priority(1),
                )
            })
    }
}
