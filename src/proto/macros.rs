//! Macros: the packet stream the website builds for `04 15`.

use serde::{Deserialize, Serialize};

use super::Packet;

pub const MAX_EVENTS: usize = 60;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub events: Vec<MacroEvent>,
    /// 0 play once, 1 play `count` times, 2 stop when pressed again, 3 release to stop, 4 click to play.
    pub mode: u8,
    pub count: u8,
    /// One pause for every event in place of the recorded ones, which stay so the user can switch back.
    #[serde(default)]
    pub even: Option<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MacroEvent {
    /// HID keyboard usage.
    pub usage: u8,
    pub down: bool,
    /// Wait after this event; the keyboard takes 1–255 ms.
    pub delay_ms: u16,
}

/// Macro data starts at byte 400 (packet 6, byte 16); before it, one 4-byte address per macro.
const DATA_START: usize = 400;

pub fn macro_packets(macros: &[Macro]) -> Vec<Packet> {
    let used: usize = macros.iter().map(|m| (m.events.len() + 1) * 8).sum();
    let mut buf = vec![0u8; (DATA_START + used).max(7 * 64).next_multiple_of(64)];
    let mut addr = DATA_START;
    for (i, m) in macros.iter().enumerate() {
        buf[4 * i..4 * i + 2].copy_from_slice(&(addr as u16).to_le_bytes());
        addr += (m.events.len() + 1) * 8;
    }
    let mut pos = DATA_START;
    for m in macros {
        buf[pos] = (m.events.len() * 2) as u8;
        pos += 8;
        for (k, e) in m.events.iter().enumerate() {
            // The website writes 10 for "no delay".
            let ms = m.even.unwrap_or(e.delay_ms);
            let mut delay = if ms == 0 { 10 } else { ms.min(255) as u8 };
            // The keyboard reports keys once per ms, so 1 ms between a key's own down and up (or up and
            // down) can fall into one report and the press is lost: measured as "helo" from "hello".
            if delay < 2 && m.events.get(k + 1).is_some_and(|n| n.usage == e.usage) {
                delay = 2;
            }
            buf[pos..pos + 8].copy_from_slice(&[0, 0, e.usage, if e.down { 0xB0 } else { 0x30 }, delay, 0, 0, 0x50]);
            pos += 8;
        }
    }
    let mut packets: Vec<Packet> = buf.chunks(64).map(|c| c.try_into().unwrap()).collect();
    let mut trailer = [0u8; 64];
    trailer[62] = 0xAA;
    trailer[63] = 0x55;
    packets.push(trailer);
    packets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(usage: u8, down: bool, delay_ms: u16) -> MacroEvent {
        MacroEvent { usage, down, delay_ms }
    }

    fn mac(n: usize) -> Macro {
        Macro { name: "m".into(), events: (0..n).map(|i| ev(4, i % 2 == 0, 20)).collect(), mode: 0, count: 0, even: None }
    }

    #[test]
    fn even_pause_replaces_every_delay() {
        let m = Macro { name: "a".into(), events: vec![ev(0x04, true, 66), ev(0x05, true, 140)], mode: 0, count: 0, even: Some(1) };
        let p = macro_packets(&[m]);
        assert_eq!((p[6][28], p[6][36]), (1, 1));
    }

    #[test]
    fn macros_saved_before_even_pauses_still_load() {
        let m: Macro = serde_json::from_str(r#"{"name":"a","events":[{"usage":4,"down":true,"delay_ms":30}],"mode":0,"count":0}"#).unwrap();
        assert_eq!(m.even, None);
    }

    #[test]
    fn macro_layout() {
        let m = Macro { name: "a".into(), events: vec![ev(0x04, true, 30), ev(0x04, false, 0)], mode: 0, count: 0, even: None };
        let p = macro_packets(&[m]);
        assert_eq!(p.len(), 8);
        assert_eq!(p[0][..4], [0x90, 0x01, 0, 0]);
        assert_eq!(p[6][16..24], [4, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(p[6][24..32], [0, 0, 0x04, 0xB0, 30, 0, 0, 0x50]);
        assert_eq!(p[6][32..40], [0, 0, 0x04, 0x30, 10, 0, 0, 0x50]);
        assert_eq!(p[7][62..64], [0xAA, 0x55]);
        assert!(p[7][..62].iter().all(|&b| b == 0));
        assert!(p[6][40..].iter().all(|&b| b == 0));
    }

    #[test]
    fn a_keys_own_down_and_up_are_never_1_ms_apart() {
        let l = |down| ev(0x0f, down, 1);
        let events = vec![l(true), l(false), l(true), l(false), ev(0x04, true, 1), ev(0x05, true, 1)];
        for even in [None, Some(1)] {
            let p = macro_packets(&[Macro { name: "a".into(), events: events.clone(), mode: 0, count: 0, even }]);
            let b = p.concat();
            let delays: Vec<u8> = (0..6).map(|i| b[DATA_START + 8 + 8 * i + 4]).collect();
            assert_eq!(delays, [2, 2, 2, 1, 1, 1], "even = {even:?}");
        }
    }

    #[test]
    fn macro_offsets_advance() {
        let p = macro_packets(&[mac(2), mac(3)]);
        assert_eq!(p[0][4..6], [0xA8, 0x01]);
        assert_eq!(p[6][16], 4);
        assert_eq!(p[6][16 + 24], 6);
    }

    #[test]
    fn macro_delay_is_clamped() {
        let m = Macro { name: "a".into(), events: vec![ev(4, true, 600), ev(4, false, 0)], mode: 0, count: 0, even: None };
        let p = macro_packets(&[m]);
        assert_eq!(p[6][24 + 4], 255);
        assert_eq!(p[6][32 + 4], 10);
    }

    #[test]
    fn macro_packets_grow() {
        let macros: Vec<Macro> = (0..30).map(|_| mac(10)).collect();
        let p = macro_packets(&macros);
        assert_eq!(p.len(), (400 + 30 * 11 * 8usize).div_ceil(64) + 1);
        assert_eq!(p.last().unwrap()[62..64], [0xAA, 0x55]);
    }
}
