//! The ND75's 81 physical keys: where they are drawn (in key units) and which keymap slot each one uses.
//! Generated once from the website's key tables (`reference/key-tables.json`); places and sizes follow photos of the board.

use super::keymap::Action;

pub struct PhysKey {
    pub id: &'static str,
    pub legend: &'static str,
    pub fn_legend: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub page: u8,
    pub slot: u8,
    pub default: Action,
    /// Only on ISO boards; the ND75 is ANSI, so it is never drawn.
    pub iso: bool,
}

impl PhysKey {
    pub fn index(&self) -> usize {
        self.page as usize * 16 + self.slot as usize
    }

    /// The Fn key switches layers in the firmware and can't be changed; ISO-only keys don't exist here.
    pub fn changeable(&self) -> bool {
        !self.iso && self.id != "fn"
    }
}

#[rustfmt::skip]
pub static KEYS: [PhysKey; 81] = [
    PhysKey { id: "esc", legend: "Esc", fn_legend: "Reset", x: 0_f32, y: 0_f32, w: 1_f32, page: 0, slot: 1, default: Action::Key { mods: 0, usage: 0x29 }, iso: false },
    PhysKey { id: "f1", legend: "F1", fn_legend: "F1", x: 1.3_f32, y: 0_f32, w: 1_f32, page: 0, slot: 2, default: Action::Key { mods: 0, usage: 0x3A }, iso: false },
    PhysKey { id: "f2", legend: "F2", fn_legend: "F2", x: 2.3_f32, y: 0_f32, w: 1_f32, page: 0, slot: 3, default: Action::Key { mods: 0, usage: 0x3B }, iso: false },
    PhysKey { id: "f3", legend: "F3", fn_legend: "F3", x: 3.3_f32, y: 0_f32, w: 1_f32, page: 0, slot: 4, default: Action::Key { mods: 0, usage: 0x3C }, iso: false },
    PhysKey { id: "f4", legend: "F4", fn_legend: "F4", x: 4.3_f32, y: 0_f32, w: 1_f32, page: 0, slot: 5, default: Action::Key { mods: 0, usage: 0x3D }, iso: false },
    PhysKey { id: "f5", legend: "F5", fn_legend: "F5", x: 5.55_f32, y: 0_f32, w: 1_f32, page: 0, slot: 6, default: Action::Key { mods: 0, usage: 0x3E }, iso: false },
    PhysKey { id: "f6", legend: "F6", fn_legend: "F6", x: 6.55_f32, y: 0_f32, w: 1_f32, page: 0, slot: 7, default: Action::Key { mods: 0, usage: 0x3F }, iso: false },
    PhysKey { id: "f7", legend: "F7", fn_legend: "F7", x: 7.55_f32, y: 0_f32, w: 1_f32, page: 0, slot: 8, default: Action::Key { mods: 0, usage: 0x40 }, iso: false },
    PhysKey { id: "f8", legend: "F8", fn_legend: "F8", x: 8.55_f32, y: 0_f32, w: 1_f32, page: 0, slot: 9, default: Action::Key { mods: 0, usage: 0x41 }, iso: false },
    PhysKey { id: "f9", legend: "F9", fn_legend: "F9", x: 9.8_f32, y: 0_f32, w: 1_f32, page: 0, slot: 10, default: Action::Key { mods: 0, usage: 0x42 }, iso: false },
    PhysKey { id: "f10", legend: "F10", fn_legend: "F10", x: 10.8_f32, y: 0_f32, w: 1_f32, page: 0, slot: 11, default: Action::Key { mods: 0, usage: 0x43 }, iso: false },
    PhysKey { id: "f11", legend: "F11", fn_legend: "F11", x: 11.8_f32, y: 0_f32, w: 1_f32, page: 0, slot: 12, default: Action::Key { mods: 0, usage: 0x44 }, iso: false },
    PhysKey { id: "f12", legend: "F12", fn_legend: "F12", x: 12.8_f32, y: 0_f32, w: 1_f32, page: 0, slot: 13, default: Action::Key { mods: 0, usage: 0x45 }, iso: false },
    PhysKey { id: "delete", legend: "Delete", fn_legend: "Delete", x: 14_f32, y: 0_f32, w: 1_f32, page: 7, slot: 7, default: Action::Key { mods: 0, usage: 0x4C }, iso: false },
    PhysKey { id: "insert", legend: "Insert", fn_legend: "Insert", x: 15_f32, y: 0_f32, w: 1_f32, page: 7, slot: 4, default: Action::Key { mods: 0, usage: 0x49 }, iso: false },
    PhysKey { id: "grave", legend: "~\n`", fn_legend: "~\n`", x: 0_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 3, default: Action::Key { mods: 0, usage: 0x35 }, iso: false },
    PhysKey { id: "1", legend: "!\n1", fn_legend: "!\n1", x: 1_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 4, default: Action::Key { mods: 0, usage: 0x1E }, iso: false },
    PhysKey { id: "2", legend: "@\n2", fn_legend: "@\n2", x: 2_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 5, default: Action::Key { mods: 0, usage: 0x1F }, iso: false },
    PhysKey { id: "3", legend: "#\n3", fn_legend: "#\n3", x: 3_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 6, default: Action::Key { mods: 0, usage: 0x20 }, iso: false },
    PhysKey { id: "4", legend: "$\n4", fn_legend: "$\n4", x: 4_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 7, default: Action::Key { mods: 0, usage: 0x21 }, iso: false },
    PhysKey { id: "5", legend: "%\n5", fn_legend: "%\n5", x: 5_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 8, default: Action::Key { mods: 0, usage: 0x22 }, iso: false },
    PhysKey { id: "6", legend: "^\n6", fn_legend: "^\n6", x: 6_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 9, default: Action::Key { mods: 0, usage: 0x23 }, iso: false },
    PhysKey { id: "7", legend: "&\n7", fn_legend: "&\n7", x: 7_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 10, default: Action::Key { mods: 0, usage: 0x24 }, iso: false },
    PhysKey { id: "8", legend: "*\n8", fn_legend: "*\n8", x: 8_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 11, default: Action::Key { mods: 0, usage: 0x25 }, iso: false },
    PhysKey { id: "9", legend: "(\n9", fn_legend: "(\n9", x: 9_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 12, default: Action::Key { mods: 0, usage: 0x26 }, iso: false },
    PhysKey { id: "0", legend: ")\n0", fn_legend: ")\n0", x: 10_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 13, default: Action::Key { mods: 0, usage: 0x27 }, iso: false },
    PhysKey { id: "minus", legend: "_\n-", fn_legend: "_\n-", x: 11_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 14, default: Action::Key { mods: 0, usage: 0x2D }, iso: false },
    PhysKey { id: "equal", legend: "+\n=", fn_legend: "+\n=", x: 12_f32, y: 1.25_f32, w: 1_f32, page: 1, slot: 15, default: Action::Key { mods: 0, usage: 0x2E }, iso: false },
    PhysKey { id: "backspace", legend: "Backspace", fn_legend: "Backspace", x: 13_f32, y: 1.25_f32, w: 2_f32, page: 6, slot: 7, default: Action::Key { mods: 0, usage: 0x2A }, iso: false },
    PhysKey { id: "pgup", legend: "PgUp", fn_legend: "RGB\nEffect", x: 15_f32, y: 1.25_f32, w: 1_f32, page: 7, slot: 6, default: Action::Key { mods: 0, usage: 0x4B }, iso: false },
    PhysKey { id: "tab", legend: "Tab", fn_legend: "Tab", x: 0_f32, y: 2.25_f32, w: 1.5_f32, page: 2, slot: 5, default: Action::Key { mods: 0, usage: 0x2B }, iso: false },
    PhysKey { id: "q", legend: "Q", fn_legend: "BT1", x: 1.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 6, default: Action::Key { mods: 0, usage: 0x14 }, iso: false },
    PhysKey { id: "w", legend: "W", fn_legend: "BT2", x: 2.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 7, default: Action::Key { mods: 0, usage: 0x1A }, iso: false },
    PhysKey { id: "e", legend: "E", fn_legend: "BT3", x: 3.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 8, default: Action::Key { mods: 0, usage: 0x08 }, iso: false },
    PhysKey { id: "r", legend: "R", fn_legend: "BT4", x: 4.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 9, default: Action::Key { mods: 0, usage: 0x15 }, iso: false },
    PhysKey { id: "t", legend: "T", fn_legend: "BT5", x: 5.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 10, default: Action::Key { mods: 0, usage: 0x17 }, iso: false },
    PhysKey { id: "y", legend: "Y", fn_legend: "Y", x: 6.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 11, default: Action::Key { mods: 0, usage: 0x1C }, iso: false },
    PhysKey { id: "u", legend: "U", fn_legend: "U", x: 7.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 12, default: Action::Key { mods: 0, usage: 0x18 }, iso: false },
    PhysKey { id: "i", legend: "I", fn_legend: "I", x: 8.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 13, default: Action::Key { mods: 0, usage: 0x0C }, iso: false },
    PhysKey { id: "o", legend: "O", fn_legend: "O", x: 9.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 14, default: Action::Key { mods: 0, usage: 0x12 }, iso: false },
    PhysKey { id: "p", legend: "P", fn_legend: "P", x: 10.5_f32, y: 2.25_f32, w: 1_f32, page: 2, slot: 15, default: Action::Key { mods: 0, usage: 0x13 }, iso: false },
    PhysKey { id: "lbracket", legend: "{\n[", fn_legend: "{\n[", x: 11.5_f32, y: 2.25_f32, w: 1_f32, page: 3, slot: 0, default: Action::Key { mods: 0, usage: 0x2F }, iso: false },
    PhysKey { id: "rbracket", legend: "}\n]", fn_legend: "}\n]", x: 12.5_f32, y: 2.25_f32, w: 1_f32, page: 3, slot: 1, default: Action::Key { mods: 0, usage: 0x30 }, iso: false },
    PhysKey { id: "backslash", legend: "|\n\\", fn_legend: "|\n\\", x: 13.5_f32, y: 2.25_f32, w: 1.5_f32, page: 4, slot: 3, default: Action::Key { mods: 0, usage: 0x31 }, iso: false },
    PhysKey { id: "pgdn", legend: "PgDn", fn_legend: "RGB\nColor", x: 15_f32, y: 2.25_f32, w: 1_f32, page: 7, slot: 9, default: Action::Key { mods: 0, usage: 0x4E }, iso: false },
    PhysKey { id: "caps", legend: "Caps Lock", fn_legend: "Caps Lock", x: 0_f32, y: 3.25_f32, w: 1.75_f32, page: 3, slot: 7, default: Action::Key { mods: 0, usage: 0x39 }, iso: false },
    PhysKey { id: "a", legend: "A", fn_legend: "A", x: 1.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 8, default: Action::Key { mods: 0, usage: 0x04 }, iso: false },
    PhysKey { id: "s", legend: "S", fn_legend: "S", x: 2.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 9, default: Action::Key { mods: 0, usage: 0x16 }, iso: false },
    PhysKey { id: "d", legend: "D", fn_legend: "D", x: 3.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 10, default: Action::Key { mods: 0, usage: 0x07 }, iso: false },
    PhysKey { id: "f", legend: "F", fn_legend: "F", x: 4.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 11, default: Action::Key { mods: 0, usage: 0x09 }, iso: false },
    PhysKey { id: "g", legend: "G", fn_legend: "G", x: 5.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 12, default: Action::Key { mods: 0, usage: 0x0A }, iso: false },
    PhysKey { id: "h", legend: "H", fn_legend: "H", x: 6.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 13, default: Action::Key { mods: 0, usage: 0x0B }, iso: false },
    PhysKey { id: "j", legend: "J", fn_legend: "J", x: 7.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 14, default: Action::Key { mods: 0, usage: 0x0D }, iso: false },
    PhysKey { id: "k", legend: "K", fn_legend: "K", x: 8.75_f32, y: 3.25_f32, w: 1_f32, page: 3, slot: 15, default: Action::Key { mods: 0, usage: 0x0E }, iso: false },
    PhysKey { id: "l", legend: "L", fn_legend: "L", x: 9.75_f32, y: 3.25_f32, w: 1_f32, page: 4, slot: 0, default: Action::Key { mods: 0, usage: 0x0F }, iso: false },
    PhysKey { id: "semicolon", legend: ":\n;", fn_legend: ":\n;", x: 10.75_f32, y: 3.25_f32, w: 1_f32, page: 4, slot: 1, default: Action::Key { mods: 0, usage: 0x33 }, iso: false },
    PhysKey { id: "quote", legend: "\"\n'", fn_legend: "\"\n'", x: 11.75_f32, y: 3.25_f32, w: 1_f32, page: 4, slot: 2, default: Action::Key { mods: 0, usage: 0x34 }, iso: false },
    PhysKey { id: "enter", legend: "Enter", fn_legend: "Enter", x: 12.75_f32, y: 3.25_f32, w: 2.25_f32, page: 5, slot: 5, default: Action::Key { mods: 0, usage: 0x28 }, iso: false },
    PhysKey { id: "iso_hash", legend: "|\n\\", fn_legend: "|\n\\", x: 13.75_f32, y: 3.25_f32, w: 1.25_f32, page: 6, slot: 11, default: Action::Key { mods: 0, usage: 0x32 }, iso: true },
    PhysKey { id: "lshift", legend: "Shift", fn_legend: "Shift", x: 0_f32, y: 4.25_f32, w: 2.25_f32, page: 4, slot: 9, default: Action::Key { mods: 0x02, usage: 0 }, iso: false },
    PhysKey { id: "z", legend: "Z", fn_legend: "Z", x: 2.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 10, default: Action::Key { mods: 0, usage: 0x1D }, iso: false },
    PhysKey { id: "x", legend: "X", fn_legend: "X", x: 3.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 11, default: Action::Key { mods: 0, usage: 0x1B }, iso: false },
    PhysKey { id: "c", legend: "C", fn_legend: "C", x: 4.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 12, default: Action::Key { mods: 0, usage: 0x06 }, iso: false },
    PhysKey { id: "v", legend: "V", fn_legend: "V", x: 5.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 13, default: Action::Key { mods: 0, usage: 0x19 }, iso: false },
    PhysKey { id: "b", legend: "B", fn_legend: "B", x: 6.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 14, default: Action::Key { mods: 0, usage: 0x05 }, iso: false },
    PhysKey { id: "n", legend: "N", fn_legend: "N", x: 7.25_f32, y: 4.25_f32, w: 1_f32, page: 4, slot: 15, default: Action::Key { mods: 0, usage: 0x11 }, iso: false },
    PhysKey { id: "m", legend: "M", fn_legend: "M", x: 8.25_f32, y: 4.25_f32, w: 1_f32, page: 5, slot: 0, default: Action::Key { mods: 0, usage: 0x10 }, iso: false },
    PhysKey { id: "comma", legend: "<\n,", fn_legend: "<\n,", x: 9.25_f32, y: 4.25_f32, w: 1_f32, page: 5, slot: 1, default: Action::Key { mods: 0, usage: 0x36 }, iso: false },
    PhysKey { id: "dot", legend: ">\n.", fn_legend: ">\n.", x: 10.25_f32, y: 4.25_f32, w: 1_f32, page: 5, slot: 2, default: Action::Key { mods: 0, usage: 0x37 }, iso: false },
    PhysKey { id: "slash", legend: "?\n/", fn_legend: "?\n/", x: 11.25_f32, y: 4.25_f32, w: 1_f32, page: 5, slot: 3, default: Action::Key { mods: 0, usage: 0x38 }, iso: false },
    PhysKey { id: "rshift", legend: "Shift", fn_legend: "Shift", x: 12.25_f32, y: 4.25_f32, w: 1.75_f32, page: 5, slot: 4, default: Action::Key { mods: 0x20, usage: 0 }, iso: false },
    PhysKey { id: "up", legend: "↑", fn_legend: "+\nBright", x: 14_f32, y: 4.25_f32, w: 1_f32, page: 6, slot: 5, default: Action::Key { mods: 0, usage: 0x52 }, iso: false },
    PhysKey { id: "lctrl", legend: "Ctrl", fn_legend: "Ctrl", x: 0_f32, y: 5.25_f32, w: 1.25_f32, page: 5, slot: 11, default: Action::Key { mods: 0x01, usage: 0 }, iso: false },
    PhysKey { id: "lwin", legend: "Win", fn_legend: "Win", x: 1.25_f32, y: 5.25_f32, w: 1.25_f32, page: 5, slot: 12, default: Action::Key { mods: 0x08, usage: 0 }, iso: false },
    PhysKey { id: "lalt", legend: "Alt", fn_legend: "Alt", x: 2.5_f32, y: 5.25_f32, w: 1.25_f32, page: 5, slot: 13, default: Action::Key { mods: 0x04, usage: 0 }, iso: false },
    PhysKey { id: "space", legend: "", fn_legend: "", x: 3.75_f32, y: 5.25_f32, w: 6_f32, page: 5, slot: 14, default: Action::Key { mods: 0, usage: 0x2C }, iso: false },
    PhysKey { id: "fn", legend: "Fn", fn_legend: "Fn", x: 9.75_f32, y: 5.25_f32, w: 1.25_f32, page: 6, slot: 0, default: Action::Default, iso: false },
    PhysKey { id: "rctrl", legend: "Ctrl", fn_legend: "Ctrl", x: 11_f32, y: 5.25_f32, w: 1.25_f32, page: 6, slot: 2, default: Action::Key { mods: 0x10, usage: 0 }, iso: false },
    PhysKey { id: "left", legend: "←", fn_legend: "+\nSpeed", x: 13_f32, y: 5.25_f32, w: 1_f32, page: 6, slot: 3, default: Action::Key { mods: 0, usage: 0x50 }, iso: false },
    PhysKey { id: "down", legend: "↓", fn_legend: "-\nBright", x: 14_f32, y: 5.25_f32, w: 1_f32, page: 6, slot: 4, default: Action::Key { mods: 0, usage: 0x51 }, iso: false },
    PhysKey { id: "right", legend: "→", fn_legend: "-\nSpeed", x: 15_f32, y: 5.25_f32, w: 1_f32, page: 6, slot: 6, default: Action::Key { mods: 0, usage: 0x4F }, iso: false },
];
