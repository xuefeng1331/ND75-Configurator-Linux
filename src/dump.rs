//! `nd75 --dump`: read everything the keyboard can report, change nothing.

use std::fmt::Write;

use crate::device::{self, DeviceError, ops};
use crate::proto::codes::label;
use crate::proto::{KEYS, Layer, LayerId};

pub fn dump() -> Result<String, DeviceError> {
    let (mut t, name) = device::open()?;
    let version = ops::read_info(&mut t)?;
    let main = ops::read_layer(&mut t, LayerId::Main)?;
    let fn_ = ops::read_layer(&mut t, LayerId::Fn)?;
    Ok(format_dump(&name, &version, &main, &fn_))
}

fn hex(b: [u8; 4]) -> String {
    format!("{:02X} {:02X} {:02X} {:02X}", b[0], b[1], b[2], b[3])
}

pub fn format_dump(name: &str, version: &str, main: &Layer, fn_: &Layer) -> String {
    let mut out = format!("{name}, Firmware {version}\n\n{:<12}{:<40}{}\n", "key", "Main / Fn", "raw Main | raw Fn");
    for k in KEYS.iter() {
        let (m, f) = (main.0[k.index()], fn_.0[k.index()]);
        let labels = format!("{} / {}", label(m, &[]), label(f, &[]));
        writeln!(out, "{:<12}{labels:<40}{} | {}", k.id, hex(m.encode()), hex(f.encode())).unwrap();
    }
    out.push_str("\nOther slots (set, but no key uses them):\n");
    for i in 0..144 {
        let (m, f) = (main.0[i], fn_.0[i]);
        if KEYS.iter().all(|k| k.index() != i) && (m.encode() != [0; 4] || f.encode() != [0; 4]) {
            writeln!(out, "  packet {} slot {}: {} / {}", i / 16, i % 16, label(m, &[]), label(f, &[])).unwrap();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Action, KEYS, Layer};

    #[test]
    fn dump_text_lists_every_key() {
        let mut main = Layer::defaults();
        main.0[1] = Action::Key { mods: 0, usage: 0x29 };
        main.0[8 * 16 + 3] = Action::Media(0xE2); // a slot no key uses
        let text = format_dump("ND75", "V1.0", &main, &Layer::defaults());
        assert!(text.contains("Firmware V1.0"));
        for k in KEYS.iter() {
            assert!(text.lines().any(|l| l.starts_with(&format!("{:<12}", k.id))), "{} missing", k.id);
        }
        let esc = text.lines().find(|l| l.starts_with("esc ")).unwrap();
        assert!(esc.starts_with("esc         Esc / Default"), "{esc}");
        assert!(esc.contains("02 00 29 00"));
        let other = text.split("Other slots").nth(1).expect("other slots section");
        assert!(other.contains("packet 8 slot 3") && other.contains("Mute"));
    }
}
