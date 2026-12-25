//! The website's exchange sequences, step for step.

use std::sync::atomic::{AtomicU32, Ordering};

use super::{DeviceError, Transport};
use crate::proto::lighting::Lighting;
use crate::proto::macros::{Macro, macro_packets};
use crate::proto::screen::CHUNK;
use crate::proto::{self, Layer, LayerId, LocalTime, Packet, command};

fn pause(ms: u64) {
    if !cfg!(test) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Send a command and read its reply.
fn ask(t: &mut impl Transport, cmd: u8, count: u8) -> Result<Packet, DeviceError> {
    t.send(&command(cmd, count))?;
    pause(5);
    let r = t.recv()?;
    pause(5);
    Ok(r)
}

pub fn read_info(t: &mut impl Transport) -> Result<String, DeviceError> {
    ask(t, proto::INFO, 2)?;
    let data = t.recv()?;
    pause(10);
    ask(t, proto::END, 0)?;
    ask(t, proto::INFO_END, 0)?;
    Ok(proto::parse_version(&data))
}

pub fn read_layer(t: &mut impl Transport, layer: LayerId) -> Result<Layer, DeviceError> {
    let cmd = match layer {
        LayerId::Main => proto::READ_MAIN,
        LayerId::Fn => proto::READ_FN,
    };
    ask(t, proto::START, 0)?;
    let status = ask(t, cmd, 9)?;
    if status[3] != 1 {
        return Err(DeviceError::BadReply(format!("read refused (status {})", status[3])));
    }
    let mut packets = [[0u8; 64]; 9];
    for p in &mut packets {
        pause(50);
        *p = t.recv()?;
    }
    pause(20);
    ask(t, proto::END, 0)?;
    Ok(Layer::from_packets(&packets))
}

pub fn write_layer(t: &mut impl Transport, layer: LayerId, keys: &Layer) -> Result<(), DeviceError> {
    let cmd = match layer {
        LayerId::Main => proto::WRITE_MAIN,
        LayerId::Fn => proto::WRITE_FN,
    };
    ask(t, proto::START, 0)?;
    ask(t, cmd, 9)?;
    for p in keys.to_packets() {
        t.send(&p)?;
        pause(50);
    }
    pause(20);
    t.send(&command(proto::END, 1))?;
    pause(30);
    t.recv()?;
    Ok(())
}

pub fn write_lighting(t: &mut impl Transport, l: &Lighting) -> Result<(), DeviceError> {
    ask(t, proto::START, 0)?;
    ask(t, proto::WRITE_LIGHT, 1)?;
    t.send(&l.to_packet())?;
    pause(5);
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn set_clock(t: &mut impl Transport, now: LocalTime) -> Result<(), DeviceError> {
    ask(t, proto::START, 0)?;
    ask(t, proto::CLOCK, 1)?;
    t.send(&proto::clock_packet(now))?;
    pause(5);
    t.recv()?;
    pause(20);
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn write_macros(t: &mut impl Transport, macros: &[Macro]) -> Result<(), DeviceError> {
    let packets = macro_packets(macros);
    ask(t, proto::MACRO_START, 0)?;
    ask(t, proto::WRITE_MACROS, packets.len() as u8)?;
    for p in &packets {
        t.send(p)?;
        pause(20);
    }
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn upload_screen(t: &mut impl Transport, chunks: &[Box<[u8; CHUNK]>], progress: &AtomicU32) -> Result<(), DeviceError> {
    progress.store(0, Ordering::Relaxed);
    ask(t, proto::START, 0)?;
    let mut cmd = command(proto::SCREEN, 0);
    cmd[2] = 2;
    cmd[8..10].copy_from_slice(&(chunks.len() as u16).to_le_bytes());
    t.send(&cmd)?;
    pause(5);
    t.recv()?;
    for c in chunks {
        t.send_screen(c)?;
        t.wait_screen_ack()?;
        progress.fetch_add(1, Ordering::Relaxed);
    }
    ask(t, proto::END, 0)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::FakeKeyboard;
    use crate::proto::lighting::Lighting;
    use crate::proto::macros::{Macro, MacroEvent};
    use crate::proto::{Action, LocalTime, command};

    fn sample_layer() -> Layer {
        let mut l = Layer::defaults();
        l.0[1] = Action::Media(0xE2);
        l
    }

    #[test]
    fn write_layer_sequence() {
        let mut fake = FakeKeyboard::new();
        let layer = sample_layer();
        write_layer(&mut fake, LayerId::Main, &layer).unwrap();
        let mut want = vec![command(0x18, 0), command(0x11, 9)];
        want.extend(layer.to_packets());
        want.push(command(0x02, 1));
        assert_eq!(fake.sent, want);

        let mut fake = FakeKeyboard::new();
        write_layer(&mut fake, LayerId::Fn, &layer).unwrap();
        assert_eq!(fake.sent[1], command(0x27, 9));
        assert_eq!(fake.fn_, layer.to_packets());
    }

    #[test]
    fn read_then_write_roundtrip() {
        let mut fake = FakeKeyboard::new();
        write_layer(&mut fake, LayerId::Fn, &sample_layer()).unwrap();
        assert_eq!(read_layer(&mut fake, LayerId::Fn).unwrap(), sample_layer());
        let read_cmds: Vec<u8> = fake.sent[12..].iter().map(|p| p[1]).collect();
        assert_eq!(read_cmds, [0x18, 0x26, 0x02]);
    }

    #[test]
    fn read_layer_rejects_bad_status() {
        let mut fake = FakeKeyboard::new();
        fake.status = 0;
        assert!(matches!(read_layer(&mut fake, LayerId::Main), Err(DeviceError::BadReply(_))));
    }

    #[test]
    fn write_layer_fails_cleanly_when_device_disappears() {
        let mut fake = FakeKeyboard::new();
        fake.fail_after = Some(5);
        assert_eq!(write_layer(&mut fake, LayerId::Main, &sample_layer()), Err(DeviceError::Disconnected));
    }

    #[test]
    fn clock_and_lighting_sequences() {
        let mut fake = FakeKeyboard::new();
        let t = LocalTime { year: 2026, month: 12, day: 25, hour: 21, minute: 47, second: 5, weekday: 5 };
        set_clock(&mut fake, t).unwrap();
        assert_eq!(fake.sent, vec![command(0x18, 0), command(0x28, 1), crate::proto::clock_packet(t), command(0x02, 0)]);

        let mut fake = FakeKeyboard::new();
        let l = Lighting::default_for(10);
        write_lighting(&mut fake, &l).unwrap();
        assert_eq!(fake.sent, vec![command(0x18, 0), command(0x13, 1), l.to_packet(), command(0x02, 0)]);
        assert_eq!(fake.lighting, Some(l.to_packet()));
    }

    #[test]
    fn macro_sequence_starts_with_19() {
        let mut fake = FakeKeyboard::new();
        let m = Macro { name: "a".into(), events: vec![MacroEvent { usage: 4, down: true, delay_ms: 20 }], mode: 0, count: 0 };
        write_macros(&mut fake, &[m.clone()]).unwrap();
        let packets = crate::proto::macros::macro_packets(&[m]);
        assert_eq!(fake.sent[0], command(0x19, 0));
        assert_eq!(fake.sent[1], command(0x15, packets.len() as u8));
        assert_eq!(fake.macros, packets);
        assert_eq!(*fake.sent.last().unwrap(), command(0x02, 0));
    }

    #[test]
    fn screen_sequence_counts_chunks() {
        let mut fake = FakeKeyboard::new();
        let chunks: Vec<Box<[u8; 4096]>> = (0..16).map(|i| Box::new([i as u8; 4096])).collect();
        let progress = AtomicU32::new(0);
        upload_screen(&mut fake, &chunks, &progress).unwrap();
        let cmd = fake.sent[1];
        assert_eq!((cmd[0], cmd[1], cmd[2], cmd[8], cmd[9]), (4, 0x72, 2, 16, 0));
        assert_eq!(fake.screen, chunks);
        assert_eq!(progress.load(Ordering::Relaxed), 16);
        assert_eq!(fake.sent[2], command(0x02, 0));
    }

    #[test]
    fn info_reads_version() {
        let mut fake = FakeKeyboard::new();
        assert_eq!(read_info(&mut fake).unwrap(), "V1.0");
        let cmds: Vec<u8> = fake.sent.iter().map(|p| p[1]).collect();
        assert_eq!(cmds, [0x05, 0x02, 0xF0]);
    }
}
