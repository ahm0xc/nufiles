//! The update dialog: what the new release brings and one key to take it.
//!
//! Return does the main thing for where the update is (download and install,
//! relaunch, or open the release page), Escape puts it off, S skips the
//! release. It follows the updater as it moves, so a download's progress and
//! its "Relaunch Now" show up while the dialog is open.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, Window, div, img, px, relative,
};

use super::keycap;
use crate::actions::{DialogClose, DialogConfirm, SkipUpdate};
use crate::theme::{Palette, palette};
use crate::updater::{self, Status, Updater};

pub enum UpdateDialogEvent {
    Close,
}

impl EventEmitter<UpdateDialogEvent> for UpdateDialog {}

pub struct UpdateDialog {
    focus: FocusHandle,
    _subscription: Subscription,
}

/// What Return does, as the dialog currently stands.
enum Primary {
    /// Nothing to do yet (checking, installing).
    Wait(&'static str),
    Install(&'static str),
    InstallWhenReady,
    OpenReleasePage,
    Retry,
    Close,
}

impl UpdateDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            focus,
            _subscription: cx.observe_global::<Updater>(|_, cx| cx.notify()),
        }
    }

    fn primary(cx: &App) -> Primary {
        let updater = updater::get(cx);
        let blocked = updater.install_blocker().is_some();
        match updater.status() {
            Status::Idle | Status::Checking => Primary::Wait("Checking…"),
            Status::UpToDate => Primary::Close,
            Status::Failed(_) => Primary::Retry,
            Status::Available(_) if blocked => Primary::OpenReleasePage,
            Status::Available(_) => Primary::Install("Download & Install"),
            Status::Downloading { .. } if updater.install_when_ready() => {
                Primary::Wait("Installs when downloaded")
            }
            Status::Downloading { .. } => Primary::InstallWhenReady,
            Status::Ready { .. } if blocked => Primary::OpenReleasePage,
            Status::Ready { .. } => Primary::Install("Relaunch Now"),
            Status::Installing(_) => Primary::Wait("Installing…"),
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        match Self::primary(cx) {
            Primary::Wait(_) => {}
            Primary::Install(_) | Primary::InstallWhenReady => updater::install(cx),
            Primary::OpenReleasePage => {
                updater::open_release_page(cx);
                cx.emit(UpdateDialogEvent::Close);
            }
            Primary::Retry => updater::check(true, cx),
            Primary::Close => cx.emit(UpdateDialogEvent::Close),
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        updater::dismiss(cx);
        cx.emit(UpdateDialogEvent::Close);
    }

    fn skip(&mut self, cx: &mut Context<Self>) {
        let updater = updater::get(cx);
        let skippable = matches!(
            updater.status(),
            Status::Available(_) | Status::Downloading { .. } | Status::Ready { .. }
        ) && !updater.status().manifest().is_some_and(|m| m.critical);
        if skippable {
            updater::skip(cx);
            cx.emit(UpdateDialogEvent::Close);
        }
    }
}

impl Focusable for UpdateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    key: Option<&'static str>,
    primary: bool,
    palette: &Palette,
) -> gpui::Stateful<gpui::Div> {
    let base = div()
        .id(id)
        .h(px(30.))
        .px_3()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded_md()
        .text_size(px(13.))
        .child(label.into());
    let base = if primary {
        base.bg(palette.primary)
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.primary_foreground)
            .hover(|style| style.opacity(0.9))
    } else {
        base.border_1()
            .border_color(palette.border)
            .text_color(palette.foreground)
            .hover(|style| style.bg(palette.accent))
    };
    base.when_some(key, |button, key| {
        button.child(div().text_size(px(10.)).opacity(0.75).child(key))
    })
}

impl Render for UpdateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let updater = updater::get(cx);
        let status = updater.status().clone();
        let current = updater.current_version().to_string();
        let kind = updater.kind();
        let blocker = updater.install_blocker().map(str::to_string);
        let primary = Self::primary(cx);

        let (title, subtitle): (SharedString, SharedString) = match &status {
            Status::Idle | Status::Checking => (
                "Checking for updates…".into(),
                format!("You have NuFiles {current}").into(),
            ),
            Status::UpToDate => (
                "You’re up to date".into(),
                format!("NuFiles {current} is the latest version.").into(),
            ),
            Status::Failed(error) => ("Couldn’t update NuFiles".into(), error.clone().into()),
            _ => {
                let manifest = status.manifest().expect("an update is known");
                (
                    format!("NuFiles {} is available", manifest.version).into(),
                    match kind {
                        Some(kind) => format!("{} · you have {current}", kind.label()).into(),
                        None => format!("You have {current}").into(),
                    },
                )
            }
        };

        let notes = status
            .manifest()
            .map(|manifest| manifest.plain_notes())
            .filter(|notes| !notes.is_empty());
        let critical = status.manifest().is_some_and(|manifest| manifest.critical);
        let offers_skip = matches!(
            status,
            Status::Available(_) | Status::Downloading { .. } | Status::Ready { .. }
        ) && !critical;

        let progress = status.percent();
        let state_line: Option<SharedString> = match &status {
            Status::Downloading {
                received, total, ..
            } => Some(
                format!(
                    "Downloading… {:.1} of {:.1} MB",
                    *received as f64 / 1_048_576.0,
                    *total as f64 / 1_048_576.0
                )
                .into(),
            ),
            Status::Ready { .. } if blocker.is_none() => {
                Some("Downloaded and verified. NuFiles will reopen where it is.".into())
            }
            Status::Available(_) | Status::Ready { .. } => blocker.clone().map(Into::into),
            _ => None,
        };

        let primary_button = match primary {
            Primary::Wait(label) => {
                button("update-primary", label, None, false, &palette).opacity(0.6)
            }
            Primary::Install(label) => button("update-primary", label, Some("↵"), true, &palette),
            Primary::InstallWhenReady => button(
                "update-primary",
                "Install When Ready",
                Some("↵"),
                true,
                &palette,
            ),
            Primary::OpenReleasePage => button(
                "update-primary",
                "Open Release Page",
                Some("↵"),
                true,
                &palette,
            ),
            Primary::Retry => button("update-primary", "Try Again", Some("↵"), true, &palette),
            Primary::Close => button("update-primary", "OK", Some("↵"), true, &palette),
        }
        .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)));

        let closes_only = matches!(status, Status::UpToDate);

        div()
            .key_context("UpdateDialog")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &DialogConfirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &DialogClose, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &SkipUpdate, _, cx| this.skip(cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_5()
                    .pt_5()
                    .pb_4()
                    .child(img("icon.png").size(px(48.)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.foreground)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(if matches!(status, Status::Failed(_)) {
                                        palette.destructive
                                    } else {
                                        palette.muted_foreground
                                    })
                                    .child(subtitle),
                            ),
                    ),
            )
            .when_some(notes, |dialog, notes| {
                dialog.child(
                    div()
                        .id("update-notes")
                        .mx_5()
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .rounded_md()
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.background)
                        .px_3()
                        .py_2()
                        .text_size(px(12.))
                        .line_height(px(19.))
                        .text_color(palette.foreground)
                        .whitespace_normal()
                        .child(notes),
                )
            })
            .when_some(state_line, |dialog, line| {
                dialog.child(
                    div()
                        .mx_5()
                        .mt_3()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(palette.muted_foreground)
                        .child(line)
                        .when_some(progress, |column, percent| {
                            column.child(
                                div()
                                    .h(px(4.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(palette.muted)
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .bg(palette.primary)
                                            .w(relative(percent as f32 / 100.)),
                                    ),
                            )
                        }),
                )
            })
            .child(
                div()
                    .mt_5()
                    .px_5()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_t_1()
                    .border_color(palette.border)
                    .when(offers_skip, |row| {
                        row.child(
                            button("update-skip", "Skip This Version", None, false, &palette)
                                .child(keycap("S", &palette))
                                .on_click(cx.listener(|this, _, _, cx| this.skip(cx))),
                        )
                    })
                    .child(div().flex_1())
                    .when(!closes_only, |row| {
                        row.child(
                            button(
                                "update-later",
                                if status.manifest().is_some() {
                                    "Later"
                                } else {
                                    "Close"
                                },
                                Some("esc"),
                                false,
                                &palette,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                        )
                    })
                    .child(primary_button),
            )
    }
}
