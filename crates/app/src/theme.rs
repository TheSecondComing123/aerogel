use std::path::{Path, PathBuf};

use gpui::{Pixels, Rgba, WindowBackgroundAppearance, px, rgb, rgba};
use serde::{Deserialize, Serialize};

/// With its full weight axis, which an installed font may not have.
pub const FONT: &[u8] = include_bytes!("../fonts/MonaSans.ttf");
/// Made of the same by scripts/italic.py.
pub const ITALIC: &[u8] = include_bytes!("../fonts/AerogelSansItalic.ttf");

/// The colors to pick from, by name. The first is `Theme::default`.
pub const PALETTES: [(&str, &str); 4] = [
    ("dusk", ""),
    (
        "moss",
        r##"base = "#2b4a3a"
ink = "#eef6ee"
quiet = "#adc8b6"
leave = "#f7a288"
accent = "#c3e07f"
others = ["#8fd6c9", "#f2cf8a", "#f3b4c6", "#9cc8f2", "#f5bd97"]
label = "#1d3529e6"
tints = ["#1d3529"]"##,
    ),
    (
        "ember",
        r##"base = "#59302a"
ink = "#fdf0e8"
quiet = "#dcb9aa"
leave = "#ff9f8f"
accent = "#ffc76e"
others = ["#f7a9c4", "#a8d8f0", "#c9e08a", "#8fe0cf", "#f5e6b0"]
label = "#3e1f1be6"
tints = ["#3e1f1b"]"##,
    ),
    // Catppuccin's.
    (
        "mocha",
        r##"base = "#1e1e2e"
ink = "#cdd6f4"
quiet = "#a6adc8"
leave = "#f38ba8"
accent = "#a6e3a1"
others = ["#fab387", "#89b4fa", "#f9e2af", "#94e2d5", "#f5c2e7"]
label = "#313244e6"
tints = ["#313244"]"##,
    ),
];

/// What the settings say about the look. `theme.toml` has the last word.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Style {
    /// One of `PALETTES`.
    pub colors: Option<String>,
    /// Lets the desktop through.
    pub clear: bool,
    pub text: Option<f32>,
}

impl Style {
    /// Which of `PALETTES`.
    pub fn palette(&self) -> usize {
        PALETTES.iter().position(|(name, _)| self.colors.as_deref() == Some(name)).unwrap_or(0)
    }

    fn table(&self) -> toml::Table {
        let mut table: toml::Table = toml::from_str(PALETTES[self.palette()].1).unwrap();
        if self.clear {
            table.insert("window".into(), "blurred".into());
            // Enough to read over a white desktop.
            table.insert("veil".into(), 0.85.into());
        }
        if let Some(text) = self.text {
            table.insert("text".into(), text.into());
            table.insert("name".into(), (text + 2.).into());
        }
        table
    }

    pub fn theme(&self) -> Theme {
        self.table().try_into().unwrap()
    }
}

/// Everything a user can change in `theme.toml`. Keys left out keep their default.
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub base: Rgba,
    pub ink: Rgba,
    pub quiet: Rgba,
    /// Leaving, and what of ours others should know about: a mic that is off, a shared screen.
    pub leave: Rgba,
    /// What to look at: who is there, a link, the cursor. And us, as `others` are the others.
    pub accent: Rgba,
    /// In the order they join. Someone's name has it while they talk, and their block with the camera off.
    pub others: Vec<Rgba>,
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
    /// Weight of a name at its owner's loudest. It moves there as they talk.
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
    /// How much larger than usual this is drawn. Not the user's: a large window sets it.
    #[serde(skip)]
    pub size: f32,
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
            others: vec![rgb(0x9fdcc0), rgb(0xf2cf8a), rgb(0xf3b4c6), rgb(0xd0e38c), rgb(0xf5bd97)],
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
            rest: 0.6,
            gap: 1.,
            size: 1.,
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

    /// No file means only `style`.
    pub fn load(path: &Path, style: &Style) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let wrong = |e| format!("{}: {e}", path.display());
                // On its own first, for errors that say where.
                toml::from_str::<Self>(&text).map_err(wrong)?;
                let mut table = style.table();
                table.extend(toml::from_str::<toml::Table>(&text).map_err(wrong)?);
                let theme: Self = table.try_into().map_err(wrong)?;
                if theme.tints.is_empty() {
                    return Err(format!("{}: tints needs at least one color", path.display()));
                }
                Ok(theme)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(style.theme()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// The color of someone in a call. We are 0.
    pub fn person(&self, i: usize) -> Rgba {
        // Past the last color others share theirs, but nobody has ours.
        let other = i.checked_sub(1).and_then(|i| self.others.iter().cycle().nth(i % self.others.len().max(1)));
        other.copied().unwrap_or(self.accent)
    }

    /// Size of a screen's title.
    pub fn title(&self) -> f32 {
        self.text + 21. * self.size
    }

    /// For a screen that would be lost in a large window.
    pub fn grown(&self, by: f32) -> Self {
        Self { text: self.text * by, size: self.size * by, ..self.clone() }
    }

    /// A length that grows with the words.
    pub fn px(&self, length: f32) -> Pixels {
        px(length * self.size)
    }

    /// How wide a window has room for every word in the bar.
    pub fn wordy(&self) -> f32 {
        self.text * 88.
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
    fn the_file_has_the_last_word() {
        let file = std::env::temp_dir().join(format!("aerogel-style-{}.toml", std::process::id()));
        std::fs::write(&file, "ink = \"#ff0000\"").unwrap();
        let style = Style { colors: Some("moss".into()), clear: true, text: Some(15.) };
        let theme = Theme::load(&file, &style).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(theme.ink == rgb(0xff0000) && theme.base == style.theme().base && theme.base != Theme::default().base);
        assert_eq!((theme.text, theme.name), (15., 17.));
        assert!(matches!(theme.window, Background::Blurred));
        assert!(Theme::load(&file, &Style { colors: Some("gone".into()), ..Default::default() }).unwrap().base == rgb(0x27475e));
    }

    /// As WCAG counts it.
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let light = |c: Rgba| {
            let line = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            0.2126 * line(c.r) + 0.7152 * line(c.g) + 0.0722 * line(c.b) + 0.05
        };
        (light(a) / light(b)).max(light(b) / light(a))
    }

    #[test]
    fn a_device_that_is_off_can_be_read_on_its_tint() {
        for (name, _) in PALETTES {
            let theme = Style { colors: Some(name.into()), ..Default::default() }.theme();
            for alpha in [0.2, 0.28, 0.36] {
                let blend = |base, tint| base * (1. - alpha) + tint * alpha;
                let background = Rgba {
                    r: blend(theme.base.r, theme.leave.r),
                    g: blend(theme.base.g, theme.leave.g),
                    b: blend(theme.base.b, theme.leave.b),
                    a: 1.,
                };
                assert!(contrast(theme.ink, background) >= 4.5, "{name}: word at {alpha}");
                // The word says it too, so under the mouse the icon may fade a little.
                assert!(alpha > 0.2 || contrast(theme.leave, background) >= 3., "{name}: icon");
            }
        }
    }

    #[test]
    fn every_palette_can_be_read() {
        for (name, _) in PALETTES {
            let theme = Style { colors: Some(name.into()), ..Default::default() }.theme();
            for (what, color, on, least) in [
                ("ink", theme.ink, theme.base, 7.),
                ("quiet", theme.quiet, theme.base, 4.5),
                ("accent", theme.accent, theme.base, 4.5),
                ("leave", theme.leave, theme.base, 4.5),
                ("a name", theme.ink, theme.tints[0], 7.),
                ("a talking name", theme.dark, theme.accent, 7.),
                ("a button", theme.dark, theme.leave, 7.),
            ] {
                let is = contrast(color, on);
                assert!(is >= least, "{name}: {what} is {is}");
            }
            assert!((1..20).all(|i| theme.person(i) != theme.accent), "{name}: someone has our color");
            for i in 0..=theme.others.len() {
                let color = theme.person(i);
                let (name_on, block_on) = (contrast(theme.dark, color), contrast(color, theme.tints[0]).min(contrast(color, theme.base)));
                assert!(name_on >= 7. && block_on >= 4.5, "{name}: person {i} is {name_on} and {block_on}");
            }
        }
    }

    #[test]
    fn typos_are_errors() {
        assert!(toml::from_str::<Theme>("colour = \"#fff\"").is_err());
        assert!(toml::from_str::<Theme>("ink = \"red\"").is_err());
        assert!(toml::from_str::<Theme>("window = \"glass\"").is_err());
    }
}
