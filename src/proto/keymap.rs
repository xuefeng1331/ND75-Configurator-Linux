//! Key slots: each key is 4 bytes in one of 9 packets of 16 slots.

use serde::{Deserialize, Serialize};

use super::Packet;

/// What one key does. Byte layout `[type, b1, b2, b3]`, as the website writes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Action {
    /// All-zero slot: the keyboard's own default for that key.
    Default,
    /// Type 2: modifier bits in `mods`, HID keyboard usage in `usage` (0 for a modifier-only key).
    Key { mods: u8, usage: u8 },
    /// Type 1: `kind` 1 = buttons (`value` is the button mask), 3 = wheel (`value` 0xFF up, 0x01 down).
    Mouse { kind: u8, value: u8 },
    /// Type 3: consumer-page usage (media keys).
    Media(u16),
    /// Type 6: macro number, run mode and repeat count.
    Macro { index: u8, mode: u8, count: u8 },
    /// Anything else, kept exactly as read.
    Raw([u8; 4]),
}

impl Action {
    pub fn encode(self) -> [u8; 4] {
        match self {
            Action::Default => [0; 4],
            Action::Key { mods, usage } => [2, mods, usage, 0],
            Action::Mouse { kind, value } => [1, kind, value, 0],
            Action::Media(u) => [3, u as u8, (u >> 8) as u8, 0],
            Action::Macro { index, mode, count } => [6, index, mode, count],
            Action::Raw(b) => b,
        }
    }

    pub fn decode(b: [u8; 4]) -> Action {
        match b {
            [0, 0, 0, 0] => Action::Default,
            [2, mods, usage, 0] => Action::Key { mods, usage },
            [1, kind, value, 0] => Action::Mouse { kind, value },
            [3, lo, hi, 0] => Action::Media(u16::from_le_bytes([lo, hi])),
            [6, index, mode, count] => Action::Macro { index, mode, count },
            _ => Action::Raw(b),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerId {
    Main,
    Fn,
}

/// One layer: 144 slots, index = packet * 16 + slot.
#[derive(Clone, PartialEq, Debug)]
pub struct Layer(pub [Action; 144]);

/// Packet 8 ends with this trailer, so its last slot is never a key.
const TRAILER_SLOT: usize = 8 * 16 + 15;

impl Layer {
    pub fn defaults() -> Layer {
        Layer([Action::Default; 144])
    }

    pub fn from_packets(packets: &[Packet; 9]) -> Layer {
        let mut layer = Layer::defaults();
        for (i, a) in layer.0.iter_mut().enumerate() {
            if i != TRAILER_SLOT {
                let p = &packets[i / 16];
                let o = (i % 16) * 4;
                *a = Action::decode([p[o], p[o + 1], p[o + 2], p[o + 3]]);
            }
        }
        layer
    }

    pub fn to_packets(&self) -> [Packet; 9] {
        let mut packets = [[0u8; 64]; 9];
        for (i, a) in self.0.iter().enumerate() {
            let o = (i % 16) * 4;
            packets[i / 16][o..o + 4].copy_from_slice(&a.encode());
        }
        packets[8][62] = 0xAA;
        packets[8][63] = 0x55;
        packets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::KEYS;

    fn key(id: &str) -> &'static crate::proto::PhysKey {
        KEYS.iter().find(|k| k.id == id).unwrap()
    }

    #[test]
    fn esc_is_packet0_slot1() {
        assert_eq!((key("esc").page, key("esc").slot), (0, 1));
        assert_eq!((key("delete").page, key("delete").slot), (7, 7));
        assert_eq!((key("insert").page, key("insert").slot), (7, 4));
        assert_eq!((key("fn").page, key("fn").slot), (6, 0));
    }

    #[test]
    fn slots_are_unique_and_clear_of_trailer() {
        let mut seen = std::collections::HashSet::new();
        for k in KEYS.iter() {
            assert!(seen.insert(k.index()), "{} shares a slot", k.id);
            assert_ne!(k.index(), 8 * 16 + 15, "{} sits on the trailer", k.id);
        }
        assert_eq!(seen.len(), 81);
    }

    #[test]
    fn action_roundtrip() {
        let all = [
            Action::Key { mods: 0, usage: 0x29 },
            Action::Key { mods: 0x02, usage: 0 },
            Action::Mouse { kind: 1, value: 0x10 },
            Action::Mouse { kind: 3, value: 0xFF },
            Action::Media(0x00E9),
            Action::Media(0x0221),
            Action::Macro { index: 2, mode: 1, count: 5 },
            Action::Raw([9, 1, 2, 3]),
        ];
        for a in all {
            assert_eq!(Action::decode(a.encode()), a);
        }
        assert_eq!(Action::Media(0x0221).encode(), [3, 0x21, 0x02, 0]);
        assert_eq!(Action::decode([0; 4]), Action::Default);
        assert_eq!(Action::Default.encode(), [0; 4]);
    }

    #[test]
    fn layer_packets_roundtrip() {
        let mut layer = Layer::defaults();
        layer.0[key("esc").index()] = Action::Media(0xE2);
        let packets = layer.to_packets();
        assert_eq!(Layer::from_packets(&packets), layer);
        assert_eq!(packets[8][62..64], [0xAA, 0x55]);
        assert_eq!(packets[0][4..8], [3, 0xE2, 0, 0]);
    }

    #[test]
    fn trailer_slot_is_not_decoded() {
        let mut packets = Layer::defaults().to_packets();
        packets[8][60..64].copy_from_slice(&[2, 0, 4, 0]);
        assert_eq!(Layer::from_packets(&packets).0[8 * 16 + 15], Action::Default);
    }
}
