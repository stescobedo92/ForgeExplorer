//! Compile-time allowlist. Asset lookups never interpret strings as local paths or URLs.
use std::borrow::Cow;
use warpui_core::AssetProvider;

pub struct Art;

macro_rules! bundled {
    ($($path:literal),+ $(,)?) => {
        #[cfg(test)]
        const PATHS: &[&str] = &[$($path),+];
        fn lookup(path: &str) -> Option<&'static [u8]> {
            match path {
                $($path => Some(include_bytes!(concat!("../../../assets/icons/", $path)))),+,
                _ => None,
            }
        }
    };
}

bundled!(
    "app-icon.svg",
    "glyphs/file.svg",
    "glyphs/image.svg",
    "glyphs/audio.svg",
    "glyphs/video.svg",
    "glyphs/archive.svg",
    "glyphs/document.svg",
    "glyphs/code.svg",
    "glyphs/executable.svg",
    "glyphs/home.svg",
    "glyphs/desktop.svg",
    "glyphs/downloads.svg",
    "glyphs/documents.svg",
    "glyphs/pictures.svg",
    "glyphs/music.svg",
    "glyphs/videos.svg",
    "glyphs/drive.svg",
    "glyphs/network.svg",
    "glyphs/trash.svg",
    "glyphs/folder.svg",
    "glyphs/back.svg",
    "glyphs/forward.svg",
    "glyphs/up.svg",
    "glyphs/refresh.svg",
    "glyphs/chevron-right.svg",
    "glyphs/chevron-down.svg",
    "glyphs/plus.svg",
    "glyphs/close.svg",
    "glyphs/search.svg",
    "glyphs/more.svg",
    "glyphs/cut.svg",
    "glyphs/copy.svg",
    "glyphs/paste.svg",
    "glyphs/rename.svg",
    "glyphs/share.svg",
    "glyphs/sort.svg",
    "glyphs/view.svg",
    "glyphs/details.svg",
    "glyphs/sidebar.svg",
    "glyphs/grid.svg",
    "glyphs/list.svg",
    "glyphs/sun.svg",
    "glyphs/moon.svg",
    "glyphs/monitor.svg",
    "glyphs/pin.svg",
    "glyphs/check.svg",
    "glyphs/settings.svg",
    "glyphs/minimize.svg",
    "glyphs/maximize.svg",
    "glyphs/restore.svg",
    "glyphs/clock.svg",
    "glyphs/star.svg",
    "shortcuts/desktop.svg",
    "shortcuts/downloads.svg",
    "shortcuts/documents.svg",
    "shortcuts/pictures.svg",
    "shortcuts/music.svg",
    "shortcuts/videos.svg",
);

impl AssetProvider for Art {
    fn get(&self, path: &str) -> anyhow::Result<Cow<'_, [u8]>> {
        match lookup(path) {
            Some(bytes) => Ok(Cow::Borrowed(bytes)),
            None => anyhow::bail!("Unknown built-in artwork"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::en;
    use ferric_core::Place;

    #[test]
    fn every_location_has_builtin_artwork() {
        for name in PATHS {
            assert!(matches!(Art.get(name), Ok(Cow::Borrowed(data)) if !data.is_empty()));
        }
        for place in Place::NAVIGATION {
            assert!(Art.get(en::glyph(place)).is_ok());
            assert!(Art.get(en::illustration(place)).is_ok());
        }
    }

    #[test]
    fn builtins_need_no_svg_fonts_and_invalid_xml_is_rejected() -> anyhow::Result<()> {
        use warpui_core::{assets::asset_cache::Asset, image_cache::ImageType};

        for name in PATHS {
            let ImageType::Svg { svg } = ImageType::try_from_bytes(&Art.get(name)?)? else {
                anyhow::bail!("expected a bundled SVG");
            };
            assert_eq!(svg.fontdb().faces().count(), 0);
        }
        assert!(ImageType::try_from_bytes(b"<svg><text>").is_err());
        assert!(ImageType::try_from_bytes(&[b'<', 0xff]).is_err());
        Ok(())
    }

    #[test]
    fn arbitrary_sources_are_inert_and_errors_private() {
        for name in [
            "../private",
            "/etc/private",
            r"\\host\private",
            "https://private",
            "glyphs/home.svg\0",
        ] {
            assert!(
                Art.get(name)
                    .is_err_and(|e| e.to_string() == "Unknown built-in artwork")
            );
        }
    }
}
