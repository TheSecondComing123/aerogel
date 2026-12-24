//! Where a recording goes: a folder of its own in Movies, with nothing in it that leads back into
//! the call.
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

use crate::calendar;

pub struct Folder {
    pub path: PathBuf,
}

fn all() -> PathBuf {
    // Tests have their own.
    std::env::var_os("AEROGEL_RECORDINGS").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Movies/Aerogel")
    })
}

/// `name` as part of a file's.
fn plain(name: &str) -> String {
    let letters: String = name.to_lowercase().chars().map(|letter| if letter.is_alphanumeric() { letter } else { ' ' }).collect();
    let plain: String = letters.split_whitespace().collect::<Vec<_>>().join("-").chars().take(40).collect();
    if plain.is_empty() { "call".into() } else { plain }
}

impl Folder {
    /// `name` is of the space the call is in, if it's in one.
    pub fn new(name: &str) -> Self {
        let (day, minute) = calendar::now();
        let (year, month, day) = calendar::civil(day);
        let base = format!("{year}-{month:02}-{day:02}_{:02}-{:02}_{}", minute / 60, minute % 60, plain(name));
        let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}")));
        let path = free.map(|name| all().join(name)).find(|path| !path.exists()).unwrap();
        Self { path }
    }

    pub fn film(&self) -> PathBuf {
        self.path.join("recording.mp4")
    }
}

/// Only for us to look into.
pub fn make(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(all())?;
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

#[test]
fn names_become_safe_folders() {
    for (name, want) in [("Piano lessons", "piano-lessons"), ("../../etc/passwd", "etc-passwd"), ("  Año nuevo! ", "año-nuevo"), ("🎹", "call"), ("", "call")] {
        assert_eq!(plain(name), want);
    }
    assert_eq!(plain(&"a".repeat(300)).len(), 40);
}
