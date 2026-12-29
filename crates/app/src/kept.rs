//! What was last picked, for the next time the app opens.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Kept {
    /// Each device is a `call::Choice::keep`. None is whatever fits best.
    pub mic: Option<String>,
    pub camera: Option<String>,
    pub speaker: Option<String>,
    /// Send the microphone as it is.
    pub original: bool,
    /// Don't fold the window into bubbles.
    pub stay: bool,
    /// No sound when someone comes in.
    pub quiet: bool,
    /// Don't show who waits at our link while another app is in front.
    pub unwarned: bool,
    /// How wide the chat was made.
    pub chat: Option<f32>,
    /// What we draw with, by its place in `call::Tool::ALL`.
    pub tool: Option<usize>,
    /// How thick each of the five that leave a mark draws.
    pub sizes: Option<Vec<u8>>,
    /// Older builds kept thin or thick, for all of them.
    #[serde(skip_serializing)]
    pub thick: bool,
    pub color: Option<usize>,
    /// Calls start with the mic off, or the camera.
    pub muted: bool,
    pub unseen: bool,
    /// Show everyone in a grid, not whoever talks.
    pub grid: bool,
    /// Write down who talks when.
    pub noting: bool,
    /// Send what we say as text.
    pub words: bool,
    /// What a recording leaves out or takes in besides the picture and the sound.
    pub film_no_chat: bool,
    pub film_words: bool,
    pub film_no_drawings: bool,
    /// Of `call::Tool::ALL`, the one beside the pen and the laser.
    pub third: Option<usize>,
    /// The left, middle and right of the bar and what was put away, if anything in it was moved.
    pub bar: Option<Vec<Vec<String>>>,
    /// The bar has only icons.
    pub bare: bool,
    pub style: crate::theme::Style,
    pub keys: crate::keys::Keys,
}

fn file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("kept.toml")
}

impl Kept {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        toml::from_str(&text).unwrap_or_else(|e| {
            eprintln!("kept: {e}");
            Self::default()
        })
    }

    pub fn save(&self) {
        crate::link::keep(&file(), &toml::to_string(self).unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_the_file() {
        let kept = Kept { mic: Some("Ana's \"good\" mic".into()), muted: true, style: crate::theme::Style { text: Some(15.), ..Default::default() }, ..Default::default() };
        assert_eq!(toml::from_str::<Kept>(&toml::to_string(&kept).unwrap()).unwrap(), kept);
        assert_eq!(toml::from_str::<Kept>("").unwrap(), Kept::default());
    }
}
