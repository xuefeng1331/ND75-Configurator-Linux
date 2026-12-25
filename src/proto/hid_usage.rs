//! iced's physical key codes to HID keyboard usages (page 7, US layout), for recording macros.

use iced::keyboard::key::Code;
use Code::*;

/// Runs of codes whose usages count up from the first number.
const RUNS: &[(u8, &[Code])] = &[
    (0x04, &[KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ]),
    (0x1E, &[Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0, Enter, Escape, Backspace, Tab, Space, Minus, Equal, BracketLeft, BracketRight, Backslash]),
    (0x33, &[
        Semicolon, Quote, Backquote, Comma, Period, Slash, CapsLock, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, PrintScreen, ScrollLock, Pause,
        Insert, Home, PageUp, Delete, End, PageDown, ArrowRight, ArrowLeft, ArrowDown, ArrowUp, NumLock, NumpadDivide, NumpadMultiply, NumpadSubtract,
        NumpadAdd, NumpadEnter, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, Numpad0, NumpadDecimal, IntlBackslash, ContextMenu,
    ]),
    (0x68, &[F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24]),
    (0xE0, &[ControlLeft, ShiftLeft, AltLeft, SuperLeft, ControlRight, ShiftRight, AltRight, SuperRight]),
];

pub fn usage_for(code: Code) -> Option<u8> {
    RUNS.iter().find_map(|(first, run)| run.iter().position(|&c| c == code).map(|i| first + i as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_for_letters_and_modifiers() {
        assert_eq!(usage_for(Code::KeyA), Some(0x04));
        assert_eq!(usage_for(Code::KeyZ), Some(0x1D));
        assert_eq!(usage_for(Code::Digit1), Some(0x1E));
        assert_eq!(usage_for(Code::Digit0), Some(0x27));
        assert_eq!(usage_for(Code::ShiftLeft), Some(0xE1));
        assert_eq!(usage_for(Code::SuperRight), Some(0xE7));
        assert_eq!(usage_for(Code::F1), Some(0x3A));
        assert_eq!(usage_for(Code::F24), Some(0x73));
        assert_eq!(usage_for(Code::Numpad0), Some(0x62));
        assert_eq!(usage_for(Code::F35), None);
    }
}
