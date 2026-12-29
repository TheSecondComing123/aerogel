//! The keys that do something, and which of them someone changed.
use std::collections::BTreeMap;

use gpui::{App, Context, KeyBinding, Keystroke, OperatingSystem, Subscription};

use crate::{Stage, icon, menu};

/// What was changed, by `Key::name`. An empty one has no key.
pub type Keys = BTreeMap<String, String>;

pub struct Key {
    pub name: &'static str,
    pub usual: &'static str,
    /// Works while we draw and is one key by itself. Others work anywhere in a call, also while typing.
    pub draws: bool,
}

const fn call(name: &'static str, usual: &'static str) -> Key {
    Key { name, usual, draws: false }
}

const fn draws(name: &'static str, usual: &'static str) -> Key {
    Key { name, usual, draws: true }
}

pub const KEYS: [Key; 19] = [
    call("mute", "cmd-d"),
    call("camera", "cmd-e"),
    call("share your screen", "ctrl-cmd-s"),
    call("raise your hand", "ctrl-cmd-h"),
    call("open chat", "ctrl-cmd-c"),
    call("draw", "ctrl-cmd-p"),
    call("copy the link", "shift-cmd-c"),
    call("new call", "cmd-n"),
    draws("pen", "p"),
    draws("laser", "l"),
    draws("highlighter", "h"),
    draws("arrow", "a"),
    draws("box", "r"),
    draws("text", "t"),
    draws("eraser", "e"),
    draws("next color", "c"),
    draws("thinner", "["),
    draws("thicker", "]"),
    draws("clear my lines", "x"),
];

/// The letters of a keyboard, as this Mac's most likely has them.
// ponytail: always the US one. Ask macOS for the layout once someone with another misses theirs.
pub const ROWS: [&str; 4] = ["`1234567890-=", "qwertyuiop[]\\", "asdfghjkl;'", "zxcvbnm,./"];

fn parse(text: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(text, OperatingSystem::Mac).ok()
}

impl Key {
    pub fn named(name: &str) -> &'static Key {
        KEYS.iter().find(|key| key.name == name).unwrap()
    }

    pub fn picture(&self) -> &'static [u8] {
        match self.name {
            "mute" => icon::MIC,
            "camera" => icon::CAMERA,
            "share your screen" => icon::SHARE,
            "raise your hand" => icon::HAND,
            "open chat" => icon::CHAT,
            "copy the link" => icon::LINK,
            "new call" => icon::PHONE,
            "laser" => icon::LASER,
            "highlighter" => icon::MARKER,
            "arrow" => icon::ARROW,
            "box" => icon::BOX,
            "text" => icon::TEXT,
            "eraser" => icon::ERASER,
            "next color" => icon::PALETTE,
            "thinner" => icon::MINUS,
            "thicker" => icon::PLUS,
            "clear my lines" => icon::CLEAR,
            _ => icon::PEN,
        }
    }

    pub fn usual(&self) -> Keystroke {
        parse(self.usual).unwrap()
    }

    /// None has no key. One that was changed to something that can't be has its usual one.
    pub fn now(&self, keys: &Keys) -> Option<Keystroke> {
        match keys.get(self.name) {
            Some(none) if none.is_empty() => None,
            Some(text) => Some(parse(text).filter(|stroke| refuse(stroke, self.draws).is_none()).unwrap_or(self.usual())),
            None => Some(self.usual()),
        }
    }

    /// Who has `stroke` already.
    pub fn rival(&self, stroke: &Keystroke, keys: &Keys) -> Option<&'static Key> {
        KEYS.iter().find(|key| key.name != self.name && key.draws == self.draws && key.now(keys).is_some_and(|now| same(&now, stroke)))
    }
}

fn same(a: &Keystroke, b: &Keystroke) -> bool {
    a.key == b.key && a.modifiers == b.modifiers
}

/// Why a key can't be had.
pub fn refuse(stroke: &Keystroke, draws: bool) -> Option<&'static str> {
    let (held, key) = (stroke.modifiers, stroke.key.as_str());
    if draws {
        return match key {
            "space" => Some("space is for talking."),
            _ if held.modified() || key.chars().count() > 1 => Some("one letter by itself here."),
            _ => None,
        };
    }
    if !held.platform && !held.control {
        return Some("a key needs ⌘ or ⌃ with it here.");
    }
    if key.chars().count() > 1 {
        return Some("that one is for getting around in what you type.");
    }
    match parse(&stroke.unparse(OperatingSystem::Mac)).map(|stroke| (stroke.modifiers.control, stroke.modifiers.alt, stroke.modifiers.shift, stroke.modifiers.platform))? {
        (false, false, false, true) if "acvxzbik".contains(key) => Some("that one is for what you type."),
        (false, false, true, true) if key == "z" => Some("that one is for what you type."),
        (false, false, false, true) if "qhmw,".contains(key) => Some("your mac uses that one, and it stays."),
        (false, true, false, true) if key == "h" => Some("your mac uses that one, and it stays."),
        (true, false, false, true) if key == "f" => Some("your mac uses that one, and it stays."),
        _ => None,
    }
}

/// As the menus of macOS write it.
pub fn show(stroke: &Keystroke) -> String {
    let held = stroke.modifiers;
    let signs = [(held.control, "⌃"), (held.alt, "⌥"), (held.shift, "⇧"), (held.platform, "⌘")];
    signs.iter().filter(|(held, _)| *held).map(|(_, sign)| *sign).collect::<String>() + &stroke.key.to_uppercase()
}

/// Has the keys do what they now do, and nothing else.
pub fn bind(keys: &Keys, cx: &mut App) {
    cx.clear_key_bindings();
    crate::field::bind_keys(cx);
    menu::bind_fixed(cx);
    let bound: Vec<_> = KEYS
        .iter()
        .filter_map(|key| {
            let action = menu::action(key.name)?;
            KeyBinding::load(&key.now(keys)?.unparse(OperatingSystem::Mac), action, None, false, None, cx).ok()
        })
        .collect();
    cx.bind_keys(bound);
}

/// A key being changed.
pub struct Learning {
    pub name: &'static str,
    /// Why the last one pressed can't be it.
    pub no: Option<String>,
    /// The one pressed that another has.
    pub taken: Option<(Keystroke, &'static Key)>,
    /// Takes every key there is before anything else does.
    _ear: Option<Subscription>,
}

impl Stage {
    pub fn learn(&mut self, name: &'static str, cx: &mut Context<Self>) {
        let stage = cx.weak_entity();
        let ear = cx.intercept_keystrokes(move |event, window, cx| {
            let heard = stage.update(cx, |stage, cx| {
                // They went on to do something else.
                let here = stage.settings == Some(window.window_handle());
                match here {
                    true => stage.pressed(event.keystroke.clone(), cx),
                    false => stage.learning = None,
                }
                cx.notify();
                here
            });
            if heard.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        self.learning = Some(Learning { name, no: None, taken: None, _ear: Some(ear) });
        cx.notify();
    }

    fn pressed(&mut self, stroke: Keystroke, cx: &mut Context<Self>) {
        let Some(learning) = &mut self.learning else { return };
        let key = Key::named(learning.name);
        match stroke.key.as_str() {
            "escape" => self.learning = None,
            "backspace" | "delete" if !stroke.modifiers.modified() => self.set_key(key, None, cx),
            _ => match refuse(&stroke, key.draws) {
                Some(why) => learning.no = Some(why.into()),
                None => self.give_key(key, stroke, cx),
            },
        }
    }

    /// One in the picture was clicked, for the one being changed. It keeps what is held with it.
    pub fn press_on(&mut self, letter: &str, cx: &mut Context<Self>) {
        let Some(learning) = &self.learning else { return };
        let key = Key::named(learning.name);
        let held = key.now(&self.keys).unwrap_or(key.usual());
        self.pressed(Keystroke { key: letter.into(), key_char: None, ..held }, cx);
        cx.notify();
    }

    /// Asks first if another has it.
    pub fn give_key(&mut self, key: &'static Key, stroke: Keystroke, cx: &mut Context<Self>) {
        match key.rival(&stroke, &self.keys) {
            Some(rival) => self.learning = Some(Learning { name: key.name, no: None, taken: Some((stroke, rival)), _ear: None }),
            None => self.set_key(key, Some(stroke), cx),
        }
        cx.notify();
    }

    pub fn take_key(&mut self, cx: &mut Context<Self>) {
        let Some(Learning { name, taken: Some((stroke, rival)), .. }) = self.learning.take() else { return };
        self.set_key(rival, None, cx);
        self.set_key(Key::named(name), Some(stroke), cx);
    }

    fn set_key(&mut self, key: &Key, stroke: Option<Keystroke>, cx: &mut Context<Self>) {
        match stroke {
            Some(stroke) if same(&stroke, &key.usual()) => _ = self.keys.remove(key.name),
            stroke => _ = self.keys.insert(key.name.into(), stroke.map_or(String::new(), |stroke| stroke.unparse(OperatingSystem::Mac))),
        }
        self.rekey(cx);
    }

    /// After any change to them.
    pub fn rekey(&mut self, cx: &mut Context<Self>) {
        self.learning = None;
        self.keep();
        bind(&self.keys, cx);
        menu::show(self, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_keys_can_be_had_and_no_two_are_the_same() {
        let none = Keys::new();
        for key in &KEYS {
            assert_eq!(refuse(&key.usual(), key.draws), None, "{}", key.name);
            assert!(key.rival(&key.usual(), &none).is_none(), "{}", key.name);
            assert_eq!(menu::action(key.name).is_some(), !key.draws, "{}", key.name);
        }
    }

    #[test]
    fn some_keys_are_taken_for_good() {
        let refused = |text, draws| refuse(&parse(text).unwrap(), draws).is_some();
        for text in ["cmd-q", "cmd-h", "alt-cmd-h", "cmd-m", "cmd-w", "cmd-,", "ctrl-cmd-f", "cmd-c", "cmd-v", "shift-cmd-z", "k", "shift-k", "alt-k", "cmd-left", "ctrl-space"] {
            assert!(refused(text, false), "{text}");
        }
        for text in ["space", "enter", "cmd-k", "shift-k", "tab"] {
            assert!(refused(text, true), "{text}");
        }
        assert!(!refused("ctrl-k", false) && !refused("k", true) && !refused("shift-cmd-m", false));
    }

    #[test]
    fn a_change_that_makes_no_sense_is_the_usual_key() {
        let keys = Keys::from([("mute".into(), "cmd-q".into()), ("camera".into(), String::new()), ("pen".into(), "a-b-c".into())]);
        assert_eq!(Key::named("mute").now(&keys), parse("cmd-d"));
        assert_eq!(Key::named("camera").now(&keys), None);
        assert_eq!(Key::named("pen").now(&keys), parse("p"));
        assert_eq!(show(&parse("cmd-shift-ctrl-h").unwrap()), "⌃⇧⌘H");
    }
}
