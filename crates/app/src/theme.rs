//! The app's colour tokens, the same values the Electron build kept in CSS
//! variables. They follow the system appearance, like `prefers-color-scheme`.

use gpui::{App, Global, Hsla, Rgba, WindowAppearance, rgb, rgba};
use nufiles_core::{Accent, Appearance};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    pub card: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub destructive: Hsla,
    pub border: Hsla,
    pub sidebar: Hsla,
    pub sidebar_foreground: Hsla,
    pub sidebar_accent: Hsla,
    pub sidebar_border: Hsla,
    /// The dimmed backdrop behind a dialog.
    pub scrim: Hsla,
    pub selection: Hsla,
    pub match_highlight: Hsla,
}

fn c(value: u32) -> Hsla {
    rgb(value).into()
}

fn a(value: Rgba) -> Hsla {
    value.into()
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            background: c(0xffffff),
            foreground: c(0x151a22),
            card: c(0xffffff),
            primary: c(0x0a6fe6),
            primary_foreground: c(0xffffff),
            muted: c(0xf2f4f7),
            muted_foreground: c(0x68727f),
            accent: c(0xeef1f5),
            destructive: c(0xd92d20),
            border: a(rgba(0x151a221a)),
            sidebar: c(0xf3f5f8),
            sidebar_foreground: c(0x46505e),
            sidebar_accent: c(0xe5eaf1),
            sidebar_border: a(rgba(0x151a2217)),
            scrim: a(rgba(0x00000040)),
            selection: c(0xadd6ff),
            match_highlight: a(rgba(0x0a6fe626)),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            background: c(0x0e1116),
            foreground: c(0xedf0f5),
            card: c(0x141922),
            primary: c(0x0a6fe6),
            primary_foreground: c(0xffffff),
            muted: c(0x1b212c),
            muted_foreground: c(0x8f98a6),
            accent: c(0x1b212c),
            destructive: c(0xf27d74),
            border: a(rgba(0xedf0f51a)),
            sidebar: c(0x0a0d12),
            sidebar_foreground: c(0xa6afbd),
            sidebar_accent: c(0x1b212c),
            sidebar_border: a(rgba(0xedf0f517)),
            scrim: a(rgba(0x0000008c)),
            selection: c(0x264f78),
            match_highlight: a(rgba(0x0a6fe633)),
        }
    }

    /// The palette with `accent` in place of the default blue.
    pub fn with_accent(mut self, accent: Accent) -> Self {
        let color: Hsla = rgb(accent.rgb(self.dark)).into();
        self.primary = color;
        self.match_highlight = color.opacity(if self.dark { 0.2 } else { 0.15 });
        self
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }
}

impl Global for Palette {}

/// Reads the palette the app is currently drawing with.
pub fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

/// Picks the palette for the Appearance setting (or the system's, under
/// "System") and paints it in the chosen accent; called at startup, whenever
/// macOS switches between light and dark, and whenever a setting changes.
pub fn sync(cx: &mut App) {
    let settings = crate::settings::get(cx);
    let (appearance, accent) = (settings.appearance, settings.accent);

    // NUFILES_APPEARANCE=light|dark pins the palette, for screenshots and tests.
    let base = match (std::env::var("NUFILES_APPEARANCE").as_deref(), appearance) {
        (Ok("light"), _) | (_, Appearance::Light) => Palette::light(),
        (Ok("dark"), _) | (_, Appearance::Dark) => Palette::dark(),
        (_, Appearance::System) => Palette::for_appearance(cx.window_appearance()),
    };
    let next = base.with_accent(accent);
    cx.set_global(next);

    let mode = if next.dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };
    gpui_component::Theme::change(mode, None, cx);
    let theme = gpui_component::Theme::global_mut(cx);
    theme.colors.primary = next.primary;
    theme.colors.ring = next.primary;
    theme.colors.caret = next.primary;
}

pub const UI_FONT: &str = ".SystemUIFont";
pub const MONO_FONT: &str = "Menlo";
