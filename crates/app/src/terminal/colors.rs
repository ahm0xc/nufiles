//! Terminal colours: the app's background and foreground, the same ANSI
//! palettes the xterm.js panel used, and the standard 256-colour cube.

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors as TermColors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui::{Hsla, Rgba, rgb};

use crate::theme::Palette;

const ANSI_DARK: [u32; 16] = [
    0x1c1f26, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, //
    0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
];

const ANSI_LIGHT: [u32; 16] = [
    0x000000, 0xcd3131, 0x107c10, 0x8a6d00, 0x0451a5, 0xbc05bc, 0x0598bc, 0x555555, //
    0x666666, 0xcd3131, 0x14ce14, 0xb5ba00, 0x0451a5, 0xbc05bc, 0x0598bc, 0xa5a5a5,
];

pub struct Colors<'a> {
    palette: &'a Palette,
    overrides: &'a TermColors,
}

fn from_rgb(color: Rgb) -> Hsla {
    Rgba {
        r: color.r as f32 / 255.0,
        g: color.g as f32 / 255.0,
        b: color.b as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

fn indexed(index: u8, dark: bool) -> Hsla {
    match index {
        0..=15 => rgb(if dark { ANSI_DARK } else { ANSI_LIGHT }[index as usize]).into(),
        16..=231 => {
            let index = index - 16;
            let level = |value: u8| if value == 0 { 0 } else { value * 40 + 55 };
            from_rgb(Rgb {
                r: level(index / 36),
                g: level((index / 6) % 6),
                b: level(index % 6),
            })
        }
        _ => {
            let value = (index - 232) * 10 + 8;
            from_rgb(Rgb {
                r: value,
                g: value,
                b: value,
            })
        }
    }
}

impl<'a> Colors<'a> {
    pub fn new(palette: &'a Palette, overrides: &'a TermColors) -> Self {
        Self { palette, overrides }
    }

    fn named(&self, named: NamedColor) -> Hsla {
        if let Some(color) = self.overrides[named] {
            return from_rgb(color);
        }

        let dark = self.palette.dark;
        match named {
            NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => {
                self.palette.foreground
            }
            NamedColor::DimForeground => self.palette.foreground.opacity(0.7),
            NamedColor::Background => self.palette.background,
            other => {
                let index = other as usize;
                if index < 16 {
                    indexed(index as u8, dark)
                } else {
                    // Dim variants sit after the bright ones in alacritty's table.
                    let base = index.saturating_sub(NamedColor::DimBlack as usize).min(7);
                    indexed(base as u8, dark).opacity(0.75)
                }
            }
        }
    }

    /// The colour text in `color` is drawn with.
    pub fn resolve(&self, color: Color, flags: Flags) -> Hsla {
        let color = match color {
            Color::Named(named) => self.named(named),
            Color::Spec(rgb) => from_rgb(rgb),
            Color::Indexed(index) => match self.overrides[index as usize] {
                Some(color) => from_rgb(color),
                None => indexed(index, self.palette.dark),
            },
        };

        if flags.contains(Flags::DIM) {
            color.opacity(0.7)
        } else {
            color
        }
    }

    /// A cell's background, or `None` when it is the terminal's own.
    pub fn resolve_background(&self, color: Color) -> Option<Hsla> {
        match color {
            Color::Named(NamedColor::Background)
                if self.overrides[NamedColor::Background].is_none() =>
            {
                None
            }
            other => Some(self.resolve(other, Flags::empty())),
        }
    }
}
