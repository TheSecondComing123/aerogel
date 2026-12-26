//! Someone came in: a soft sound, and the Dock if nothing else would show it.
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSRequestUserAttentionType, NSSound};
use objc2_foundation::{NSData, NSString};

use crate::Stage;

/// The page plays the same one.
const JOIN: &[u8] = include_bytes!("../../../web/src/lib/assets/join.m4a");

impl Stage {
    /// Whether this is someone new, not someone who was here before us or is back after we dropped.
    pub fn newcomer(&self, id: &str) -> bool {
        self.looked && self.state == call::State::Connected && !self.tiles.iter().any(|tile| tile.id == id)
    }

    pub fn greet(&mut self) {
        // Tests run on other threads.
        let Some(main) = MainThreadMarker::new().filter(|_| !crate::hidden()) else {
            return;
        };
        if self.chimes {
            self.ring();
        }
        if !self.folded {
            bounce(main);
        }
    }

    /// For a message: the small windows don't show it.
    pub fn nudge(&self) {
        if let Some(main) = MainThreadMarker::new().filter(|_| !crate::hidden()) {
            bounce(main);
        }
    }

    /// Plays it on the speaker in use.
    pub fn ring(&mut self) {
        if std::env::var_os("AEROGEL_NO_AUDIO").is_some() {
            return;
        }
        // Kept, or it would end with this function.
        let sound = self.chime.get_or_insert_with(|| {
            NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(JOIN)).expect("our own sound")
        });
        // From the start, if two come at once.
        sound.stop();
        let speaker = self.using.as_ref().and_then(|using| call::uid(&using[1].as_ref()?.id));
        sound.setPlaybackDeviceIdentifier(speaker.map(|uid| NSString::from_str(&uid)).as_deref());
        sound.play();
    }
}

/// Once, in the Dock, if we aren't in front.
fn bounce(main: MainThreadMarker) {
    let app = NSApplication::sharedApplication(main);
    if !app.isActive() {
        app.requestUserAttention(NSRequestUserAttentionType::InformationalRequest);
    }
}

/// None until someone comes.
pub type Chime = Option<Retained<NSSound>>;
