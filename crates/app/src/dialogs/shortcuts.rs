//! The keyboard cheatsheet, opened with ⌘/ and closed with Escape.

use gpui::{FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div, px};

use super::keycap;
use crate::theme::Palette;

pub struct Group {
    pub title: &'static str,
    pub shortcuts: &'static [(&'static [&'static str], &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group {
        title: "Navigate",
        shortcuts: &[
            (&["↑", "↓"], "Move"),
            (&["⇧↑", "⇧↓"], "Extend selection"),
            (&["→"], "Open folder"),
            (&["←"], "Up a folder"),
            (&["⌘[", "⌘]"], "Back and forward"),
            (&["⌘⇧G"], "Go to folder"),
            (&["⌘F"], "Search"),
            (&["Type"], "Jump to an item"),
        ],
    },
    Group {
        title: "Files",
        shortcuts: &[
            (&["Space"], "Quick Look"),
            (&["Return", "⌘O"], "Open"),
            (&["F2"], "Rename"),
            (&["⌘↵"], "Actions menu"),
            (&["⌘C"], "Copy"),
            (&["⌘X"], "Cut"),
            (&["⌘V"], "Paste"),
            (&["⌘⌥V"], "Move here"),
            (&["⌘⌫"], "Move to Trash"),
            (&["⌘⇧N"], "New folder"),
            (&["⌘Z"], "Undo"),
        ],
    },
    Group {
        title: "View",
        shortcuts: &[
            (&["⌘S"], "Toggle sidebar"),
            (&["⌘⇧."], "Show hidden files"),
            (&["⌘J"], "Toggle terminal"),
            (&["⌘/"], "Keyboard shortcuts"),
            (&["⌘,"], "Settings"),
            (&["esc"], "Close a dialog"),
        ],
    },
];

pub fn render(palette: &Palette) -> impl IntoElement {
    let section = |group: &Group| {
        let mut list = div().mt_2().flex().flex_col();
        for (keys, label) in group.shortcuts {
            let mut caps = div().flex_shrink_0().flex().items_center().gap_1();
            for key in *keys {
                caps = caps.child(keycap(*key, palette));
            }
            list = list.child(
                div()
                    .py(px(3.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .child(*label),
                    )
                    .child(caps),
            );
        }

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.muted_foreground)
                    .child(group.title),
            )
            .child(list)
    };

    div()
        .key_context("Dialog")
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(palette.border)
                .px_5()
                .py_3()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.foreground)
                        .child("Keyboard shortcuts"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(11.))
                        .text_color(palette.muted_foreground)
                        .child(keycap("esc", palette))
                        .child("close"),
                ),
        )
        .child(
            div()
                .p_5()
                .flex()
                .gap_8()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_6()
                        .child(section(&GROUPS[0]))
                        .child(section(&GROUPS[2])),
                )
                .child(div().flex_1().child(section(&GROUPS[1]))),
        )
}
