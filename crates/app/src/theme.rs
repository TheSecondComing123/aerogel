use std::path::{Path, PathBuf};

use gpui::{Rgba, WindowBackgroundAppearance, rgb, rgba};
use serde::Deserialize;

/// The installed SF snaps to its named weights; the same font added from its file gets the full
/// weight axis, which the speaking weight needs.
pub const FONT_FILE: &str = "/System/Library/Fonts/SFNS.ttf";

/// Everything a user can change in `theme.toml`. Keys left out keep their default.
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub base: Rgba,
    pub ink: Rgba,
    pub quiet: Rgba,
    pub leave: Rgba,
    /// The main button of a screen, and the name of whoever is talking.
    pub accent: Rgba,
    pub window: Background,
    /// How opaque `base` is when the window lets the desktop through, 0 to 1.
    pub veil: f32,
    pub font: String,
    /// Weight of all text at rest, 100 to 900.
    pub weight: f32,
    /// Weight of a name at its owner's loudest. It moves there from `weight` as they talk.
    pub loud: f32,
    pub text: f32,
    /// Size of the names on tiles.
    pub name: f32,
    /// Behind each name, so it reads over any video.
    pub label: Rgba,
    /// One per person, given in order as people join, behind their video and filling
    /// their tile when the camera is off. Reused after nine.
    pub tints: Vec<Rgba>,
    pub header: f32,
    pub bar: f32,
    pub bar_at: Edge,
    /// How visible the bars stay once the mouse rests, 0 to 1. 1 keeps them as they are.
    pub rest: f32,
    pub gap: f32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    Opaque,
    Transparent,
    Blurred,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    Bottom,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            base: rgb(0x121820),
            ink: rgb(0xdce4ec),
            quiet: rgb(0x8a96a3),
            leave: rgb(0xf08a72),
            accent: rgb(0x8cc4f0),
            window: Background::Opaque,
            veil: 0.64,
            font: ".SF NS".into(),
            weight: 400.,
            loud: 800.,
            text: 13.,
            name: 15.,
            label: rgba(0x0c1016b3),
            tints: [
                0x5f7f8c, 0x8c6f5a, 0x6d8a5e, 0x8a5f6b, 0x5f6f8f, 0x8a835c, 0x4f807a, 0x7f6a55,
                0x6a7f93,
            ]
            .map(rgb)
            .into(),
            header: 36.,
            bar: 44.,
            bar_at: Edge::Bottom,
            rest: 0.35,
            gap: 1.,
        }
    }
}

impl Theme {
    /// `AEROGEL_THEME`, else `~/.config/aerogel/theme.toml`.
    pub fn path() -> PathBuf {
        std::env::var_os("AEROGEL_THEME").map_or_else(
            || Path::new(&std::env::var_os("HOME").unwrap_or_default()).join(".config/aerogel/theme.toml"),
            PathBuf::from,
        )
    }

    /// No file means the defaults.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let theme: Self =
                    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                if theme.tints.is_empty() {
                    return Err(format!("{}: tints needs at least one color", path.display()));
                }
                Ok(theme)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// For the chat, which is read rather than glanced at.
    pub fn chat(&self) -> Self {
        Self { text: self.text + 2., ..self.clone() }
    }

    pub fn background(&self) -> Rgba {
        match self.window {
            Background::Opaque => self.base,
            _ => Rgba { a: self.veil, ..self.base },
        }
    }

    pub fn appearance(&self) -> WindowBackgroundAppearance {
        match self.window {
            Background::Opaque => WindowBackgroundAppearance::Opaque,
            Background::Transparent => WindowBackgroundAppearance::Transparent,
            Background::Blurred => WindowBackgroundAppearance::Blurred,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_keeps_defaults() {
        let theme: Theme = toml::from_str("ink = \"#ff0000\"\nbar_at = \"top\"\ngap = 4").unwrap();
        assert!(theme.ink == rgb(0xff0000));
        assert_eq!(theme.bar_at, Edge::Top);
        assert_eq!(theme.gap, 4.);
        assert!(theme.base == rgb(0x121820));
    }

    #[test]
    fn typos_are_errors() {
        assert!(toml::from_str::<Theme>("colour = \"#fff\"").is_err());
        assert!(toml::from_str::<Theme>("ink = \"red\"").is_err());
        assert!(toml::from_str::<Theme>("window = \"glass\"").is_err());
    }
}
