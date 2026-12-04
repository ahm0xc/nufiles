//! A tiny UI driver for development: `NUFILES_SCRIPT` is a `;`-separated list
//! of steps run against the first window once it has painted:
//!
//! - a keystroke, such as `down`, `cmd-f` or `shift-up`
//! - `type:text` to type characters
//! - `wait:ms` to let background work land
//! - `snap:name` to save the rendered frame to `$NUFILES_SNAPSHOT_DIR/name.png`
//! - `print:quicklook` to report whether the Quick Look panel is up
//! - `quit`
//!
//! Steps go to the active window, falling back to the first one.

use std::time::Duration;

use gpui::{App, Keystroke};

pub fn run(cx: &mut App) {
    let Ok(script) = std::env::var("NUFILES_SCRIPT") else {
        return;
    };
    let directory = std::env::var("NUFILES_SNAPSHOT_DIR").unwrap_or_else(|_| ".".into());

    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(1200))
            .await;

        for step in script
            .split(';')
            .map(str::trim)
            .filter(|step| !step.is_empty())
        {
            // Steps go to the window in front, so ⌘, can be followed into Settings.
            let Some(window) =
                cx.update(|cx| cx.active_window().or_else(|| cx.windows().first().copied()))
            else {
                return;
            };

            if let Some(ms) = step.strip_prefix("wait:") {
                cx.background_executor()
                    .timer(Duration::from_millis(ms.parse().unwrap_or(300)))
                    .await;
                continue;
            }
            if step == "print:quicklook" {
                let open = cx.update(|_| crate::platform::quick_look::is_open());
                eprintln!("quicklook open={open}");
                continue;
            }
            if step == "quit" {
                cx.update(|cx| cx.quit());
                return;
            }
            if let Some(name) = step.strip_prefix("snap:") {
                let path = format!("{directory}/{name}.png");
                let _ = window.update(cx, |_, window, _| match window.render_to_image() {
                    Ok(image) => {
                        if let Err(error) = image.save(&path) {
                            eprintln!("snapshot {path}: {error}");
                        } else {
                            eprintln!("snapshot {path}");
                        }
                    }
                    Err(error) => eprintln!("snapshot {path}: {error}"),
                });
                continue;
            }

            let keystrokes: Vec<String> = match step.strip_prefix("type:") {
                Some(text) => text
                    .chars()
                    .map(|ch| {
                        if ch == ' ' {
                            "space".into()
                        } else {
                            ch.to_string()
                        }
                    })
                    .collect(),
                None => vec![step.to_string()],
            };
            for key in keystrokes {
                match Keystroke::parse(Box::leak(key.clone().into_boxed_str())).ok() {
                    Some(mut keystroke) => {
                        if keystroke.key_char.is_none() && key.chars().count() == 1 {
                            keystroke.key_char = Some(key.clone());
                        }
                        let _ = window.update(cx, |_, window, cx| {
                            window.dispatch_keystroke(keystroke, cx);
                        });
                    }
                    None => eprintln!("bad keystroke {key}"),
                }
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
            }
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
        }
    })
    .detach();
}
