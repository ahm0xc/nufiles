//! NuFiles: a keyboard-first file explorer for macOS, drawn with GPUI.

mod actions;
mod assets;
mod dialogs;
mod platform;
mod settings;
mod settings_window;
#[cfg(feature = "snapshot")]
mod snapshot;
mod terminal;
mod theme;
mod updater;
mod workspace;

use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};

use workspace::Workspace;

fn open_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1080.), px(670.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("NuFiles".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(14.))),
        }),
        window_min_size: Some(size(px(640.), px(420.))),
        app_owns_titlebar_drag: true,
        ..Default::default()
    };

    let result = cx.open_window(options, |window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        cx.new(|cx| gpui_component::Root::new(workspace, window, cx))
    });

    if let Err(error) = result {
        eprintln!("nufiles: could not open a window: {error}");
    }
}

fn main() {
    // Startup timing for the benchmark: how long until the first frame.
    let launched = std::time::Instant::now();

    let app = gpui_platform::application().with_assets(assets::Assets);

    // Clicking the Dock icon with no window open brings one back.
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_window(cx);
        }
    });

    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        settings::init(cx);
        theme::sync(cx);
        // A changed setting can change the palette; every window redraws with it.
        cx.observe_global::<settings::AppSettings>(|cx| {
            theme::sync(cx);
            cx.refresh_windows();
        })
        .detach();
        actions::bind_keys(cx);
        cx.set_menus(actions::menus());
        cx.on_action(|_: &actions::Quit, cx| cx.quit());
        cx.on_action(|_: &actions::OpenSettings, cx| settings_window::open(cx));
        cx.on_action(|_: &actions::CheckForUpdates, cx| updater::check_now(cx));
        updater::init(cx);

        open_window(cx);

        if std::env::var_os("NUFILES_BENCH").is_some() {
            cx.on_next_frame_or_now(launched);
        }

        #[cfg(feature = "snapshot")]
        snapshot::run(cx);

        cx.activate(true);
    });
}

trait BenchHooks {
    fn on_next_frame_or_now(&mut self, launched: std::time::Instant);
}

impl BenchHooks for App {
    /// Prints the time to the first painted frame, for `bench/`'s startup probe.
    fn on_next_frame_or_now(&mut self, launched: std::time::Instant) {
        if let Some(window) = self.windows().first().copied() {
            let _ = window.update(self, move |_, window, _| {
                window.on_next_frame(move |_, _| {
                    println!("NUFILES_FIRST_FRAME_MS={}", launched.elapsed().as_millis());
                });
            });
        }
    }
}
