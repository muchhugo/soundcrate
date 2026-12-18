//! Files built into the app that GPUI loads by path: the interface icons.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("ui/", $name, ".svg"), include_bytes!(concat!("../../assets/ui/", $name, ".svg")))),*
        ];
    };
}

icons!(
    "arrow-down",
    "arrow-up",
    "back",
    "check",
    "chevron",
    "clock",
    "close",
    "collection",
    "drag",
    "duplicates",
    "filter",
    "folder",
    "forward",
    "heart",
    "heart-fill",
    "info",
    "minus",
    "note",
    "packs",
    "pause",
    "play",
    "plus",
    "search",
    "settings",
    "similar",
    "shuffle",
    "more",
    "volume",
    "volume-off",
    "previous",
    "next",
    "loop",
    "oneshot",
    "sort",
    "sounds",
    "sparkle",
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads() {
        for (path, _) in ICONS {
            let bytes = Assets.load(path).unwrap().unwrap();
            assert!(bytes.starts_with(b"<svg"), "{path}");
        }
        assert!(Assets.load("ui/nope.svg").unwrap().is_none());
    }
}
