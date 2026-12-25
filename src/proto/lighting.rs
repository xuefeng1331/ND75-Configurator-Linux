//! Lighting effects and the one packet that sets them.

use serde::{Deserialize, Serialize};

use super::Packet;

pub struct Effect {
    pub name: &'static str,
    /// Whether a colour (and the Multicolour switch) applies.
    pub color: bool,
    /// Direction choices as (byte value, name).
    pub directions: &'static [(u8, &'static str)],
}

const NONE: &[(u8, &str)] = &[];
const SIDEWAYS: &[(u8, &str)] = &[(0, "Left"), (1, "Right")];
const UPDOWN: &[(u8, &str)] = &[(2, "Up"), (3, "Down")];

const fn fx(name: &'static str, color: bool, directions: &'static [(u8, &'static str)]) -> Effect {
    Effect { name, color, directions }
}

/// In the website's order; the packet's byte 0 is the index + 1 (Off is 0).
pub static EFFECTS: [Effect; 20] = [
    fx("Static", true, NONE),
    fx("Light on press", true, NONE),
    fx("Dark on press", true, NONE),
    fx("Starlight", true, NONE),
    fx("Snowfall", true, NONE),
    fx("Blossom", false, NONE),
    fx("Breathing", true, NONE),
    fx("Spectrum cycle", false, NONE),
    fx("Fountain", true, NONE),
    fx("Crossing", true, UPDOWN),
    fx("Wave", true, SIDEWAYS),
    fx("Swirl", true, SIDEWAYS),
    fx("Reactive", true, NONE),
    fx("Burst", true, NONE),
    fx("Ripple", true, NONE),
    fx("Stream", true, SIDEWAYS),
    fx("Peaks", true, NONE),
    fx("Rain", true, SIDEWAYS),
    fx("Shuttle", true, NONE),
    fx("Off", false, NONE),
];

pub const OFF: u8 = 19;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Lighting {
    /// Index into `EFFECTS`.
    pub effect: u8,
    pub rgb: [u8; 3],
    pub multicolor: bool,
    /// 0..=5
    pub brightness: u8,
    /// 0..=5
    pub speed: u8,
    pub direction: u8,
}

impl Lighting {
    /// The website's starting values for each effect.
    pub fn default_for(effect: u8) -> Lighting {
        if effect == OFF {
            return Lighting { effect, rgb: [0; 3], multicolor: false, brightness: 0, speed: 0, direction: 0 };
        }
        Lighting { effect, rgb: [255, 0, 0], multicolor: effect != 1, brightness: 5, speed: 3, direction: if effect == 9 { 3 } else { 0 } }
    }

    pub fn to_packet(&self) -> Packet {
        let mut p = [0u8; 64];
        p[0] = if self.effect == OFF { 0 } else { self.effect + 1 };
        p[1..4].copy_from_slice(&self.rgb);
        p[8] = self.multicolor as u8;
        p[9] = self.brightness;
        p[10] = self.speed;
        p[11] = self.direction;
        p[14] = 0xAA;
        p[15] = 0x55;
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_defaults_match_website() {
        let p = Lighting::default_for(0).to_packet();
        assert_eq!(p[..16], [1, 255, 0, 0, 0, 0, 0, 0, 1, 5, 3, 0, 0, 0, 0xAA, 0x55]);
        assert!(p[16..].iter().all(|&b| b == 0));
        assert_eq!(Lighting::default_for(1).to_packet()[8], 0);
        assert_eq!(Lighting::default_for(9).to_packet()[11], 3);
        let off = Lighting::default_for(19).to_packet();
        assert_eq!(off[..16], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xAA, 0x55]);
    }

    #[test]
    fn lighting_fields() {
        let l = Lighting { effect: 10, rgb: [1, 2, 3], multicolor: false, brightness: 2, speed: 4, direction: 1 };
        let p = l.to_packet();
        assert_eq!(p[0], 11);
        assert_eq!(p[1..4], [1, 2, 3]);
        assert_eq!(p[8..12], [0, 2, 4, 1]);
    }

    #[test]
    fn effect_table() {
        assert_eq!(EFFECTS.len(), 20);
        assert_eq!(EFFECTS[10].name, "Wave");
        assert_eq!(EFFECTS[9].directions, &[(2, "Up"), (3, "Down")]);
        assert_eq!(EFFECTS[17].directions, &[(0, "Left"), (1, "Right")]);
        assert!(!EFFECTS[5].color && !EFFECTS[7].color && !EFFECTS[19].color && EFFECTS[0].color);
        assert_eq!(EFFECTS[19].name, "Off");
    }
}
