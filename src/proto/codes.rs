//! Human names for key actions, and the list the key picker offers.

use std::sync::LazyLock;

use super::Action;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    LettersNumbers,
    FKeysNav,
    Modifiers,
    Numpad,
    Media,
    Mouse,
    Macros,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::LettersNumbers => "Letters & numbers",
            Category::FKeysNav => "F-keys & navigation",
            Category::Modifiers => "Modifiers",
            Category::Numpad => "Numpad",
            Category::Media => "Media",
            Category::Mouse => "Mouse",
            Category::Macros => "Macros",
        }
    }
}

pub struct Choice {
    pub label: &'static str,
    /// Extra search words.
    pub words: &'static str,
    pub action: Action,
    pub category: Category,
}

use Category::*;

/// HID keyboard usages the picker offers, with their names.
const KEYBOARD: &[(u8, &str, Category)] = &[
    (0x04, "A", LettersNumbers), (0x05, "B", LettersNumbers), (0x06, "C", LettersNumbers), (0x07, "D", LettersNumbers),
    (0x08, "E", LettersNumbers), (0x09, "F", LettersNumbers), (0x0A, "G", LettersNumbers), (0x0B, "H", LettersNumbers),
    (0x0C, "I", LettersNumbers), (0x0D, "J", LettersNumbers), (0x0E, "K", LettersNumbers), (0x0F, "L", LettersNumbers),
    (0x10, "M", LettersNumbers), (0x11, "N", LettersNumbers), (0x12, "O", LettersNumbers), (0x13, "P", LettersNumbers),
    (0x14, "Q", LettersNumbers), (0x15, "R", LettersNumbers), (0x16, "S", LettersNumbers), (0x17, "T", LettersNumbers),
    (0x18, "U", LettersNumbers), (0x19, "V", LettersNumbers), (0x1A, "W", LettersNumbers), (0x1B, "X", LettersNumbers),
    (0x1C, "Y", LettersNumbers), (0x1D, "Z", LettersNumbers),
    (0x1E, "1", LettersNumbers), (0x1F, "2", LettersNumbers), (0x20, "3", LettersNumbers), (0x21, "4", LettersNumbers),
    (0x22, "5", LettersNumbers), (0x23, "6", LettersNumbers), (0x24, "7", LettersNumbers), (0x25, "8", LettersNumbers),
    (0x26, "9", LettersNumbers), (0x27, "0", LettersNumbers),
    (0x28, "Enter", LettersNumbers), (0x29, "Esc", LettersNumbers), (0x2A, "Backspace", LettersNumbers),
    (0x2B, "Tab", LettersNumbers), (0x2C, "Space", LettersNumbers), (0x2D, "Minus -", LettersNumbers),
    (0x2E, "Equal =", LettersNumbers), (0x2F, "Left bracket [", LettersNumbers), (0x30, "Right bracket ]", LettersNumbers),
    (0x31, "Backslash \\", LettersNumbers), (0x32, "ISO #", LettersNumbers), (0x33, "Semicolon ;", LettersNumbers),
    (0x34, "Quote '", LettersNumbers), (0x35, "Grave `", LettersNumbers), (0x36, "Comma ,", LettersNumbers),
    (0x37, "Period .", LettersNumbers), (0x38, "Slash /", LettersNumbers), (0x39, "Caps Lock", LettersNumbers),
    (0x3A, "F1", FKeysNav), (0x3B, "F2", FKeysNav), (0x3C, "F3", FKeysNav), (0x3D, "F4", FKeysNav),
    (0x3E, "F5", FKeysNav), (0x3F, "F6", FKeysNav), (0x40, "F7", FKeysNav), (0x41, "F8", FKeysNav),
    (0x42, "F9", FKeysNav), (0x43, "F10", FKeysNav), (0x44, "F11", FKeysNav), (0x45, "F12", FKeysNav),
    (0x68, "F13", FKeysNav), (0x69, "F14", FKeysNav), (0x6A, "F15", FKeysNav), (0x6B, "F16", FKeysNav),
    (0x6C, "F17", FKeysNav), (0x6D, "F18", FKeysNav), (0x6E, "F19", FKeysNav), (0x6F, "F20", FKeysNav),
    (0x70, "F21", FKeysNav), (0x71, "F22", FKeysNav), (0x72, "F23", FKeysNav), (0x73, "F24", FKeysNav),
    (0x46, "Print Screen", FKeysNav), (0x47, "Scroll Lock", FKeysNav), (0x48, "Pause", FKeysNav),
    (0x49, "Insert", FKeysNav), (0x4A, "Home", FKeysNav), (0x4B, "Page Up", FKeysNav), (0x4C, "Delete", FKeysNav),
    (0x4D, "End", FKeysNav), (0x4E, "Page Down", FKeysNav), (0x4F, "Right arrow", FKeysNav),
    (0x50, "Left arrow", FKeysNav), (0x51, "Down arrow", FKeysNav), (0x52, "Up arrow", FKeysNav),
    (0x65, "Menu", FKeysNav),
    (0x53, "Num Lock", Numpad), (0x54, "Numpad /", Numpad), (0x55, "Numpad *", Numpad), (0x56, "Numpad -", Numpad),
    (0x57, "Numpad +", Numpad), (0x58, "Numpad Enter", Numpad), (0x59, "Numpad 1", Numpad), (0x5A, "Numpad 2", Numpad),
    (0x5B, "Numpad 3", Numpad), (0x5C, "Numpad 4", Numpad), (0x5D, "Numpad 5", Numpad), (0x5E, "Numpad 6", Numpad),
    (0x5F, "Numpad 7", Numpad), (0x60, "Numpad 8", Numpad), (0x61, "Numpad 9", Numpad), (0x62, "Numpad 0", Numpad),
    (0x63, "Numpad .", Numpad),
];

/// Modifier bits, in the order combos are written.
const MODIFIERS: [(u8, &str, &str); 8] = [
    (0x01, "Left Ctrl", "Ctrl"), (0x02, "Left Shift", "Shift"), (0x04, "Left Alt", "Alt"), (0x08, "Left Win", "Win"),
    (0x10, "Right Ctrl", "Ctrl"), (0x20, "Right Shift", "Shift"), (0x40, "Right Alt", "Alt"), (0x80, "Right Win", "Win"),
];

/// Consumer usages the website offers.
const MEDIA: &[(u16, &str, &str)] = &[
    (0xCD, "Play / Pause", "media music"), (0xB5, "Next track", "media music"), (0xB6, "Previous track", "media music"),
    (0xB7, "Stop", "media music"), (0xE2, "Mute", "media sound audio"), (0xE9, "Volume up", "media sound audio"),
    (0xEA, "Volume down", "media sound audio"), (0x183, "Media player", "media music"), (0x18A, "Mail", "email"),
    (0x192, "Calculator", "calc"), (0x194, "My computer", "files explorer"), (0x221, "Web search", "browser"),
    (0x223, "Web home", "browser"), (0x224, "Web back", "browser"), (0x225, "Web forward", "browser"),
    (0x227, "Web refresh", "browser reload"), (0x22A, "Favourites", "browser bookmarks"),
];

pub const MOUSE: &[(u8, u8, &str)] = &[
    (1, 0x01, "Left click"), (1, 0x02, "Right click"), (1, 0x04, "Middle click"), (1, 0x08, "Forward button"),
    (1, 0x10, "Back button"), (3, 0xFF, "Scroll up"), (3, 0x01, "Scroll down"),
];

pub static CHOICES: LazyLock<Vec<Choice>> = LazyLock::new(|| {
    let keys = KEYBOARD.iter().map(|&(usage, label, category)| Choice { label, words: "", action: Action::Key { mods: 0, usage }, category });
    let mods = MODIFIERS.iter().map(|&(mods, label, _)| Choice { label, words: "modifier", action: Action::Key { mods, usage: 0 }, category: Modifiers });
    let media = MEDIA.iter().map(|&(u, label, words)| Choice { label, words, action: Action::Media(u), category: Media });
    let mouse = MOUSE.iter().map(|&(kind, value, label)| Choice { label, words: "mouse", action: Action::Mouse { kind, value }, category: Mouse });
    keys.chain(mods).chain(media).chain(mouse).collect()
});

pub fn matches(c: &Choice, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    c.label.to_lowercase().contains(&q) || c.words.contains(&q)
}

fn usage_name(usage: u8) -> Option<&'static str> {
    KEYBOARD.iter().find(|k| k.0 == usage).map(|k| k.1)
}

pub fn label(a: Action, macro_names: &[String]) -> String {
    match a {
        Action::Default => "Default".into(),
        Action::Key { mods, usage: 0 } => match MODIFIERS.iter().find(|m| m.0 == mods) {
            Some(m) => m.1.into(),
            None => combo(mods),
        },
        Action::Key { mods, usage } => {
            let key = usage_name(usage).map_or_else(|| format!("Key {usage:#04x}"), str::to_string);
            if mods == 0 { key } else { format!("{}+{key}", combo(mods)) }
        }
        Action::Media(u) => MEDIA.iter().find(|m| m.0 == u).map_or_else(|| format!("Media {u:#06x}"), |m| m.1.into()),
        Action::Mouse { kind, value } => MOUSE
            .iter()
            .find(|m| (m.0, m.1) == (kind, value))
            .map_or_else(|| format!("Mouse {kind:02x} {value:02x}"), |m| m.2.into()),
        Action::Macro { index, .. } => match macro_names.get(index as usize) {
            Some(name) => format!("Macro: {name}"),
            None => format!("Macro {}", index + 1),
        },
        Action::Raw(b) => format!("Unknown ({:02X} {:02X} {:02X} {:02X})", b[0], b[1], b[2], b[3]),
    }
}

/// "Ctrl+Shift" from modifier bits; left and right count the same.
fn combo(mods: u8) -> String {
    let mut names: Vec<&str> = Vec::new();
    for short in ["Ctrl", "Shift", "Alt", "Win"] {
        if MODIFIERS.iter().any(|m| m.2 == short && mods & m.0 != 0) {
            names.push(short);
        }
    }
    names.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Action;

    #[test]
    fn labels() {
        let none: &[String] = &[];
        assert_eq!(label(Action::Key { mods: 0, usage: 0x29 }, none), "Esc");
        assert_eq!(label(Action::Key { mods: 0x02, usage: 0 }, none), "Left Shift");
        assert_eq!(label(Action::Key { mods: 0x01, usage: 0x06 }, none), "Ctrl+C");
        assert_eq!(label(Action::Key { mods: 0x03, usage: 0x06 }, none), "Ctrl+Shift+C");
        assert_eq!(label(Action::Media(0xE9), none), "Volume up");
        assert_eq!(label(Action::Mouse { kind: 1, value: 1 }, none), "Left click");
        assert_eq!(label(Action::Mouse { kind: 3, value: 0xFF }, none), "Scroll up");
        assert_eq!(label(Action::Macro { index: 0, mode: 0, count: 0 }, &["copy all".to_string()]), "Macro: copy all");
        assert_eq!(label(Action::Macro { index: 3, mode: 0, count: 0 }, none), "Macro 4");
        assert_eq!(label(Action::Default, none), "Default");
        assert_eq!(label(Action::Raw([9, 1, 2, 3]), none), "Unknown (09 01 02 03)");
    }

    #[test]
    fn search() {
        let found = |q: &str| CHOICES.iter().filter(|c| matches(c, q)).map(|c| c.label).collect::<Vec<_>>();
        let vol = found("vol");
        assert!(vol.contains(&"Volume up") && vol.contains(&"Volume down"));
        assert!(found("calc").contains(&"Calculator"));
        assert!(found("mouse").contains(&"Left click"));
        assert!(found("VOLUME").contains(&"Volume up"));
    }

    #[test]
    fn every_choice_has_unique_action() {
        let mut seen = std::collections::HashSet::new();
        for c in CHOICES.iter() {
            assert!(seen.insert(c.action.encode()), "{} repeats an action", c.label);
            assert_ne!(c.category, Category::Macros);
        }
    }

    #[test]
    fn every_category_but_macros_has_choices() {
        for cat in [Category::LettersNumbers, Category::FKeysNav, Category::Modifiers, Category::Numpad, Category::Media, Category::Mouse] {
            assert!(CHOICES.iter().any(|c| c.category == cat), "{} is empty", cat.title());
        }
    }
}
