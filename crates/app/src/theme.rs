use std::path::{Path, PathBuf};

use gpui::{Pixels, Rgba, WindowBackgroundAppearance, px, rgb, rgba};
use serde::{Deserialize, Serialize};

use crate::ended::hex;

/// With its full weight axis, which an installed font may not have.
pub const FONT: &[u8] = include_bytes!("../fonts/MonaSans.ttf");
/// Made of the same by scripts/italic.py.
pub const ITALIC: &[u8] = include_bytes!("../fonts/AerogelSansItalic.ttf");

/// The colors to pick from, by name. The first is `Theme::default`.
pub const PALETTES: [(&str, &str); 12] = [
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
    (
        "tide",
        r##"base = "#0f3d44"
ink = "#e6f6f4"
quiet = "#9cc4c2"
leave = "#ffa391"
accent = "#ffd479"
others = ["#8fe3d0", "#f6b3c8", "#a9cdf7", "#c8e68a", "#f7bf98"]
label = "#092b31e6"
tints = ["#092b31"]"##,
    ),
    (
        "grape",
        r##"base = "#3a2a52"
ink = "#f3ecfb"
quiet = "#c0b1d6"
leave = "#ffa08e"
accent = "#9be8c2"
others = ["#f7d07c", "#f5b0cf", "#9fd0f7", "#d3e588", "#f8bd95"]
label = "#281c3ce6"
tints = ["#281c3c"]"##,
    ),
    (
        "honey",
        r##"base = "#4a3a14"
ink = "#fbf3dc"
quiet = "#d3c193"
leave = "#ffa48f"
accent = "#93d6fb"
others = ["#f8d36c", "#a4e0b4", "#f6b5c6", "#d8e486", "#f9c193"]
label = "#33270ae6"
tints = ["#33270a"]"##,
    ),
    (
        "berry",
        r##"base = "#521f3d"
ink = "#fdeef4"
quiet = "#dcb0c4"
leave = "#ffb38a"
accent = "#ffd98a"
others = ["#f9a9c9", "#9fdcf5", "#b8e6a0", "#8fe3d4", "#d9c4f7"]
label = "#39132ae6"
tints = ["#39132a"]"##,
    ),
    (
        "slate",
        r##"base = "#2a2e33"
ink = "#eef0f2"
quiet = "#b1b8bf"
leave = "#ff9c8a"
accent = "#f4c751"
others = ["#8fd3f4", "#a5e0b0", "#f5b1cb", "#c9b8f5", "#f6bd94"]
label = "#1b1e22e6"
tints = ["#1b1e22"]"##,
    ),
    (
        "night",
        r##"base = "#0b1220"
ink = "#dde7f5"
quiet = "#8fa3bd"
leave = "#ff8f85"
accent = "#6fe3d2"
others = ["#ffc86b", "#86b6ff", "#f7a6c8", "#b9e37a", "#ffb089"]
dark = "#0b1220"
label = "#18233ae6"
tints = ["#18233a"]"##,
    ),
    // Light ones: people and buttons are deep, and `dark` is what is written on them.
    (
        "paper",
        r##"base = "#f1f3f6"
ink = "#16202a"
quiet = "#4d5b69"
leave = "#a3271c"
accent = "#184f8c"
others = ["#1c5a3a", "#7a2468", "#704400", "#0e5560", "#8a2143"]
dark = "#fbfcfe"
light = 300
label = "#ffffffe6"
tints = ["#dfe4ea"]"##,
    ),
    (
        "blush",
        r##"base = "#f8e6e4"
ink = "#2c1620"
quiet = "#6b4a55"
leave = "#9c2318"
accent = "#7c1f4b"
others = ["#1d4d86", "#1e5637", "#6b4200", "#0f5158", "#55308a"]
dark = "#fff8f6"
light = 300
label = "#fff8f6e6"
tints = ["#eed3d1"]"##,
    ),
];

/// Someone's own colors, instead of one of `PALETTES`.
pub const OWN: &str = "own";

/// What the settings say about the look. `theme.toml` has the last word.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Style {
    /// One of `PALETTES`, or `OWN`.
    pub colors: Option<String>,
    /// The two that `OWN` is made of, as they were picked.
    pub base: Option<String>,
    pub accent: Option<String>,
    /// Lets the desktop through.
    pub clear: bool,
    pub text: Option<f32>,
    /// The bar is over the call, not under it.
    pub top: bool,
}

impl Style {
    /// Which of `PALETTES`.
    pub fn palette(&self) -> usize {
        PALETTES.iter().position(|(name, _)| self.colors.as_deref() == Some(name)).unwrap_or(0)
    }

    pub fn own(&self) -> bool {
        self.colors.as_deref() == Some(OWN)
    }

    /// What `OWN` is made of: the background, and our color.
    pub fn picked(&self) -> [Rgba; 2] {
        let or = |color: &Option<String>, usual| color.as_deref().and_then(|color| Rgba::try_from(color).ok()).unwrap_or(rgb(usual));
        [or(&self.base, 0x203e46), or(&self.accent, 0xe0457b)]
    }

    fn table(&self) -> toml::Table {
        let mut table: toml::Table = match self.own() {
            true => derive(self.picked()),
            false => toml::from_str(PALETTES[self.palette()].1).unwrap(),
        };
        if self.clear {
            table.insert("window".into(), "blurred".into());
            // Enough to read over a white desktop.
            table.insert("veil".into(), 0.85.into());
        }
        if self.top {
            table.insert("bar_at".into(), "top".into());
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
    /// Words on a button or name filled with a color.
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

/// Of a mark inside something else: a check, a knob. The web page has the same three, in `app.css`.
pub const CORNER_SMALL: f32 = 3.;
/// Of what is pressed, and of a label.
pub const CORNER: f32 = 5.;
/// Of what holds those: a panel, a group, a message.
pub const CORNER_LARGE: f32 = 8.;

/// Spacing for labels, grouped controls, and separate sections before a call.
pub const SPACE_SMALL: f32 = 8.;
pub const SPACE_MEDIUM: f32 = 16.;
pub const SPACE_LARGE: f32 = 24.;

/// How tall what is pressed is when it is one of a few in a row. The web page has the same three, in `app.css`.
pub const HIGH_SMALL: f32 = 24.;
/// And on its own: a button in the bar or in a panel.
pub const HIGH: f32 = 30.;
/// What a screen is for, and what is filled in.
pub const HIGH_LARGE: f32 = 36.;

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

    /// What says less than the rest: a tip, a count.
    pub fn small(&self) -> f32 {
        self.text - self.size
    }

    /// What is over the rest, and what is read for longer.
    pub fn head(&self) -> f32 {
        self.text + 2. * self.size
    }

    /// A question that has a panel to itself.
    pub fn lead(&self) -> f32 {
        self.text + 7. * self.size
    }

    /// Size of a screen's title.
    pub fn title(&self) -> f32 {
        self.text + 21. * self.size
    }

    /// A caret or a check.
    pub fn icon_small(&self) -> f32 {
        self.text - self.size
    }

    /// Beside words.
    pub fn icon(&self) -> f32 {
        self.text + 3. * self.size
    }

    /// In a button.
    pub fn icon_large(&self) -> f32 {
        self.text + 5. * self.size
    }

    /// In a button that has no word.
    pub fn icon_tool(&self) -> f32 {
        self.text + 9. * self.size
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
        Self { text: self.head(), ..self.clone() }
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

/// The colors that `theme.toml` sets, which no pick in the settings changes.
pub fn held() -> Vec<String> {
    let file: toml::Table = std::fs::read_to_string(Theme::path()).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default();
    ["base", "ink", "quiet", "leave", "accent", "others", "dark", "label", "tints"].iter().filter(|key| file.contains_key(**key)).map(|key| key.to_string()).collect()
}

/// How much light a color gives, 0 to 1, as WCAG counts it.
fn glow(c: Rgba) -> f32 {
    let line = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    0.2126 * line(c.r) + 0.7152 * line(c.g) + 0.0722 * line(c.b)
}

/// As WCAG counts it.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (glow(a) + 0.05, glow(b) + 0.05);
    (a / b).max(b / a)
}

/// `t` of the way from one color to another. In the steps a file can say.
fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let part = |from: f32, to: f32| ((from * (1. - t) + to * t) * 255.).round() / 255.;
    Rgba { r: part(from.r, to.r), g: part(from.g, to.g), b: part(from.b, to.b), a: 1. }
}

/// A theme from the background and our color. Every one it makes can be read, so it may move them.
fn derive([base, accent]: [Rgba; 2]) -> toml::Table {
    let (black, white) = (rgb(0x000000), rgb(0xffffff));
    // In the middle neither dark nor light words can be read.
    let day = glow(base) >= 0.3;
    let mut base = mix(base, base, 0.);
    while if day { glow(base) < 0.6 } else { glow(base) > 0.05 } {
        base = mix(base, if day { white } else { black }, 0.04);
    }
    let ink = mix(base, if day { rgb(0x10161d) } else { white }, 0.92);
    let dark = if day { mix(base, white, 0.7) } else { rgb(0x11181f) };
    let tint = if day { mix(base, ink, 0.09) } else { mix(base, black, 0.25) };
    let label = if day { dark } else { tint };
    let reads = |color| [base, tint, label].into_iter().all(|on| contrast(color, on) >= 4.5);
    // Toward the end the words are at, until it does.
    let fit = |mut color: Rgba| {
        while !(reads(color) && contrast(dark, color) >= 7.) {
            color = mix(color, if day { black } else { white }, 0.04);
        }
        color
    };
    let mut quiet = mix(base, ink, if day { 0.7 } else { 0.62 });
    while !reads(quiet) {
        quiet = mix(quiet, ink, 0.08);
    }
    let accent = fit(mix(accent, accent, 0.));
    let mut others = match day {
        true => [0x1c5a3a, 0x7a2468, 0x704400, 0x0e5560, 0x8a2143, 0x184f8c],
        false => [0x9fdcc0, 0xf2cf8a, 0xf3b4c6, 0xd0e38c, 0xf5bd97, 0x9cc8f2],
    }
    .map(rgb)
    .to_vec();
    // Not the one most like ours.
    let turn = |color| gpui::Hsla::from(color).h;
    let far = |color: Rgba| {
        let off = (turn(color) - turn(accent)).abs();
        off.min(1. - off)
    };
    let nearest = (0..others.len()).min_by(|&a, &b| far(others[a]).total_cmp(&far(others[b]))).unwrap();
    others.remove(nearest);
    let mut table = toml::Table::new();
    let leave = fit(rgb(if day { 0xa3271c } else { 0xf59b86 }));
    for (key, color) in [("base", base), ("ink", ink), ("quiet", quiet), ("leave", leave), ("accent", accent), ("dark", dark)] {
        table.insert(key.into(), hex(color).into());
    }
    table.insert("others".into(), others.into_iter().map(|color| hex(fit(color))).collect::<Vec<_>>().into());
    table.insert("label".into(), format!("{}e6", hex(label)).into());
    table.insert("tints".into(), vec![hex(tint)].into());
    if day {
        table.insert("light".into(), 300.into());
    }
    table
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
        let style = Style { colors: Some("moss".into()), clear: true, text: Some(15.), ..Default::default() };
        let theme = Theme::load(&file, &style).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(theme.ink == rgb(0xff0000) && theme.base == style.theme().base && theme.base != Theme::default().base);
        assert_eq!((theme.text, theme.name), (15., 17.));
        assert!(matches!(theme.window, Background::Blurred));
        assert!(Theme::load(&file, &Style { colors: Some("gone".into()), ..Default::default() }).unwrap().base == rgb(0x27475e));
    }

    fn can_be_read(name: &str, theme: &Theme) {
        let opaque = Rgba { a: 1., ..theme.label };
        for (what, color, on, least) in [
            ("ink", theme.ink, theme.base, 7.),
            ("quiet", theme.quiet, theme.base, 4.5),
            ("accent", theme.accent, theme.base, 4.5),
            ("leave", theme.leave, theme.base, 4.5),
            ("a name", theme.ink, theme.tints[0], 7.),
            ("a name over a video", theme.ink, opaque, 7.),
            ("quiet words over a video", theme.quiet, opaque, 4.5),
            ("a mic that is off over a video", theme.leave, opaque, 4.5),
            ("a talking name", theme.dark, theme.accent, 7.),
            ("a button", theme.dark, theme.leave, 7.),
            ("the main button", theme.dark, theme.ink, 7.),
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
        for alpha in [0.2, 0.28, 0.36] {
            let tint = mix(theme.base, theme.leave, alpha);
            assert!(contrast(theme.ink, tint) >= 4.5, "{name}: the word of a device that is off, at {alpha}");
            // The word says it too, so under the mouse the icon may fade a little.
            assert!(alpha > 0.2 || contrast(theme.leave, tint) >= 3., "{name}: its icon");
        }
    }

    #[test]
    fn every_palette_can_be_read() {
        for (name, _) in PALETTES {
            can_be_read(name, &Style { colors: Some(name.into()), ..Default::default() }.theme());
        }
    }

    #[test]
    fn any_two_colors_make_a_theme_that_can_be_read() {
        let steps = [0, 25, 51, 90, 128, 170, 204, 230, 255];
        let all: Vec<_> = (0..9 * 9 * 9).map(|i| format!("#{:02x}{:02x}{:02x}", steps[i / 81], steps[i / 9 % 9], steps[i % 9])).collect();
        // Each background, with colors from all over.
        for (i, base) in all.iter().enumerate() {
            for accent in all.iter().skip(i % 37).step_by(37).chain([base]) {
                let style = Style { colors: Some(OWN.into()), base: Some(base.clone()), accent: Some(accent.clone()), ..Default::default() };
                can_be_read(&format!("{base} and {accent}"), &style.theme());
            }
        }
        let own = Style { colors: Some(OWN.into()), base: Some("what".into()), ..Default::default() };
        assert!(own.picked()[0] == rgb(0x203e46) && own.theme().base == own.picked()[0], "a color it can't read is the usual one");
    }

    #[test]
    fn typos_are_errors() {
        assert!(toml::from_str::<Theme>("colour = \"#fff\"").is_err());
        assert!(toml::from_str::<Theme>("ink = \"red\"").is_err());
        assert!(toml::from_str::<Theme>("window = \"glass\"").is_err());
    }
}
