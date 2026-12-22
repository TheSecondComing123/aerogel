//! The microphone, camera and speakers last picked, for the next time the app opens.
use serde::{Deserialize, Serialize};

/// Each is a `call::Choice::keep`. None is whatever fits best.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Kept {
    pub mic: Option<String>,
    pub camera: Option<String>,
    pub speaker: Option<String>,
}

fn file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("devices.toml")
}

impl Kept {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        toml::from_str(&text).unwrap_or_else(|e| {
            eprintln!("devices: {e}");
            Self::default()
        })
    }

    pub fn save(&self) {
        let file = file();
        let text = toml::to_string(self).unwrap();
        if let Err(e) = std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, text)) {
            eprintln!("devices: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_the_file() {
        let kept = Kept { mic: Some("Ana's \"good\" mic".into()), ..Default::default() };
        assert_eq!(toml::from_str::<Kept>(&toml::to_string(&kept).unwrap()).unwrap(), kept);
        assert_eq!(toml::from_str::<Kept>("").unwrap(), Kept::default());
    }
}
