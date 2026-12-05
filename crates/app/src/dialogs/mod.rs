//! The palettes and cards that float over the file list.

pub mod go_to_path;
pub mod search;
pub mod shortcuts;
pub mod update;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div, px,
    relative,
};

use crate::theme::{Palette, palette};

/// A dialog card over a dimmed window, 12% down from the top like the web build.
pub fn frame(content: AnyElement, max_width: f32, cx: &App) -> AnyElement {
    let palette = palette(cx);

    div()
        .size_full()
        .flex()
        .justify_center()
        .items_start()
        .px_6()
        .pt(relative(0.12))
        .bg(palette.scrim)
        .child(
            div()
                .id("dialog-card")
                .w_full()
                .max_w(px(max_width))
                .overflow_hidden()
                .rounded_xl()
                .border_1()
                .border_color(palette.border)
                .bg(palette.card)
                .shadow_2xl()
                // Clicks inside the card must not reach the backdrop, which closes it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(content),
        )
        .into_any_element()
}

pub fn keycap(label: impl Into<gpui::SharedString>, palette: &Palette) -> impl IntoElement {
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
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(palette.muted_foreground)
        .child(label.into())
}

/// The strip of key hints along the bottom of a palette.
pub fn hint(keys: &[&'static str], label: &'static str, palette: &Palette) -> impl IntoElement {
    let mut row = div().flex_shrink_0().flex().items_center().gap(px(4.));
    for key in keys {
        row = row.child(keycap(*key, palette));
    }
    row.child(div().ml(px(2.)).child(label))
}
