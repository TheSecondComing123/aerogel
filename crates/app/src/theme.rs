use std::path::{Path, PathBuf};

use gpui::{Rgba, WindowBackgroundAppearance, rgb, rgba};
use serde::Deserialize;

/// With its full weight axis, which an installed font may not have.
pub const FONT: &[u8] = include_bytes!("../fonts/MonaSans.ttf");

/// Everything a user can change in `theme.toml`. Keys left out keep their default.
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub base: Rgba,
    pub ink: Rgba,
    pub quiet: Rgba,
    /// Leaving, and what of ours others should know about: a mic that is off, a shared screen.
    pub leave: Rgba,
    /// The name of whoever is talking.
    pub accent: Rgba,
    /// Words on a button or name filled with one of the light colors.
    pub dark: Rgba,
    pub window: Background,
    /// How opaque `base` is when the window lets the desktop through, 0 to 1.
    pub veil: f32,
    pub font: String,
    /// Weight of all text at rest, 100 to 900.
    pub weight: f32,
    /// Weight of the large words: titles, and names without a video.
    pub light: f32,
    /// Weight of a name at its owner's loudest. It moves there as they talk. Open buttons have it too.
    pub loud: f32,
    pub text: f32,
    /// Size of the names on tiles.
    pub name: f32,
    /// Behind each name, so it reads over any video.
    pub label: Rgba,
    /// Behind someone's video, and filling their tile when the camera is off. With more than one,
    /// people get them in the order they join.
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
            base: rgb(0x27475e),
            ink: rgb(0xeaf2fc),
            quiet: rgb(0xa9c0d0),
            leave: rgb(0xf59b86),
            accent: rgb(0x8cc4f0),
            dark: rgb(0x11181f),
            window: Background::Opaque,
            veil: 0.64,
            font: "Mona Sans".into(),
            weight: 400.,
            light: 250.,
            loud: 850.,
            text: 13.,
            name: 15.,
            label: rgba(0x1d384be6),
            tints: vec![rgb(0x1d384b)],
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

    /// Size of a screen's title.
    pub fn title(&self) -> f32 {
        self.text + 21.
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
        assert!(theme.base == rgb(0x27475e));
    }

    #[test]
    fn typos_are_errors() {
        assert!(toml::from_str::<Theme>("colour = \"#fff\"").is_err());
        assert!(toml::from_str::<Theme>("ink = \"red\"").is_err());
        assert!(toml::from_str::<Theme>("window = \"glass\"").is_err());
    }
}
