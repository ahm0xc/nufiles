//! Everything the UI draws from disk is compiled into the binary: the coloured
//! file-type icons, the handful of Lucide glyphs the chrome uses, and the
//! component library's own icons as a fallback.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "icons/*.svg"]
#[include = "file-icons/*.svg"]
#[include = "icon.png"]
struct Embedded;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(file) = Embedded::get(path) {
            return Ok(Some(file.data));
        }

        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names: Vec<SharedString> = Embedded::iter()
            .filter(|name| name.starts_with(path))
            .map(|name| SharedString::from(name.into_owned()))
            .collect();
        names.extend(gpui_kit_assets::Assets.list(path)?);
        Ok(names)
    }
}

/// The asset path of a coloured file-type icon, by the id `nufiles_core::file_icon_id` returns.
pub fn file_icon(id: &str) -> SharedString {
    SharedString::from(format!("file-icons/{id}.svg"))
}

/// The asset path of a monochrome UI glyph.
pub fn glyph(name: &str) -> SharedString {
    SharedString::from(format!("icons/{name}.svg"))
}
