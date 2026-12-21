use std::path::{Path, PathBuf};

use gpui::{Rgba, WindowBackgroundAppearance, rgb};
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
    pub window: Background,
    /// How opaque `base` is when the window lets the desktop through, 0 to 1.
    pub veil: f32,
    pub font: String,
    pub text: f32,
    pub header: f32,
    pub bar: f32,
    pub bar_at: Edge,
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
            window: Background::Opaque,
            veil: 0.64,
            font: ".SF NS".into(),
            text: 13.,
            header: 36.,
            bar: 44.,
            bar_at: Edge::Bottom,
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
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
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
