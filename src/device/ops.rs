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

/// Send a command the keyboard must accept. 0xFF means refused (0 and 1 are both normal):
/// close the session so the keyboard isn't left waiting, and fail.
fn ask_ok(t: &mut impl Transport, cmd: u8, count: u8) -> Result<Packet, DeviceError> {
    let r = ask(t, cmd, count)?;
    if r[3] == 0xFF {
        ask(t, proto::END, 0)?;
        return Err(DeviceError::BadReply(format!("the keyboard refused command {cmd:#04x} (status 255)")));
    }
    Ok(r)
}

/// Open a session. A session left half-read (by a crash or another program) answers 0xFF to everything
/// until the next END, so on refusal close it and open again.
fn begin(t: &mut impl Transport, open: u8) -> Result<(), DeviceError> {
    if ask(t, open, 0)?[3] == 0xFF {
        ask(t, proto::END, 0)?;
        ask_ok(t, open, 0)?;
    }
    Ok(())
}

/// Send a read command and take exactly `n` data packets, then close the session.
/// The keyboard has one reply slot: the command's echo is usually already replaced by the first data
/// packet when we look, so skip the echo only if it's still there. END answers 1 only when every
/// packet was taken; anything else means we fell out of step.
/// `took` counts the packets as they come.
fn read_data(t: &mut impl Transport, cmd: u8, n: usize, took: &AtomicU32) -> Result<Vec<Packet>, DeviceError> {
    t.send(&command(cmd, n as u8))?;
    pause(10);
    let first = t.recv()?;
    let mut data = Vec::with_capacity(n);
    if first[0] == 4 && first[1] == cmd {
        if first[3] == 0xFF {
            ask(t, proto::END, 0)?;
            return Err(DeviceError::BadReply("the keyboard refused to read (status 255)".into()));
        }
    } else {
        data.push(first);
        took.fetch_add(1, Ordering::Relaxed);
    }
    while data.len() < n {
        pause(5);
        data.push(t.recv()?);
        took.fetch_add(1, Ordering::Relaxed);
    }
    pause(20);
    let end = ask(t, proto::END, 0)?;
    if end[3] != 1 {
        return Err(DeviceError::BadReply(format!("the keyboard's replies fell out of step (status {})", end[3])));
    }
    Ok(data)
}

pub fn read_info(t: &mut impl Transport) -> Result<String, DeviceError> {
    // The real keyboard refuses INFO about half the time unless a session is open first.
    begin(t, proto::START)?;
    let data = read_data(t, proto::INFO, 2, &AtomicU32::new(0))?;
    Ok(proto::parse_version(&data[0]))
}

pub fn read_layer(t: &mut impl Transport, layer: LayerId) -> Result<Layer, DeviceError> {
    read_layer_counting(t, layer, &AtomicU32::new(0))
}

pub fn read_layer_counting(t: &mut impl Transport, layer: LayerId, took: &AtomicU32) -> Result<Layer, DeviceError> {
    let cmd = match layer {
        LayerId::Main => proto::READ_MAIN,
        LayerId::Fn => proto::READ_FN,
    };
    begin(t, proto::START)?;
    let data = read_data(t, cmd, 9, took)?;
    Ok(Layer::from_packets(&data.try_into().expect("read_data returns 9 packets")))
}

pub fn write_layer(t: &mut impl Transport, layer: LayerId, keys: &Layer) -> Result<(), DeviceError> {
    let cmd = match layer {
        LayerId::Main => proto::WRITE_MAIN,
        LayerId::Fn => proto::WRITE_FN,
    };
    begin(t, proto::START)?;
    ask_ok(t, cmd, 9)?;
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
    begin(t, proto::START)?;
    ask_ok(t, proto::WRITE_LIGHT, 1)?;
    t.send(&l.to_packet())?;
    pause(5);
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn set_clock(t: &mut impl Transport, now: LocalTime) -> Result<(), DeviceError> {
    begin(t, proto::START)?;
    ask_ok(t, proto::CLOCK, 1)?;
    t.send(&proto::clock_packet(now))?;
    pause(5);
    t.recv()?;
    pause(20);
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn write_macros(t: &mut impl Transport, macros: &[Macro]) -> Result<(), DeviceError> {
    let packets = macro_packets(macros);
    // The packet count travels in one byte, and the address table has room for 100 macros.
    if packets.len() > 255 || macros.len() > 100 {
        return Err(DeviceError::TooMuchMacroData);
    }
    begin(t, proto::MACRO_START)?;
    ask_ok(t, proto::WRITE_MACROS, packets.len() as u8)?;
    for p in &packets {
        t.send(p)?;
        pause(20);
    }
    ask(t, proto::END, 0)?;
    Ok(())
}

pub fn upload_screen(t: &mut impl Transport, chunks: &[Box<[u8; CHUNK]>], progress: &AtomicU32) -> Result<(), DeviceError> {
    progress.store(0, Ordering::Relaxed);
    begin(t, proto::START)?;
    let mut cmd = command(proto::SCREEN, 0);
    cmd[2] = 2;
    cmd[8..10].copy_from_slice(&(chunks.len() as u16).to_le_bytes());
    t.send(&cmd)?;
    pause(5);
    if t.recv()?[3] == 0xFF {
        ask(t, proto::END, 0)?;
        return Err(DeviceError::BadReply("the keyboard refused the picture (status 255)".into()));
    }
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
    fn read_layer_rejects_refusal() {
        let mut fake = FakeKeyboard::new();
        fake.status = 0xFF;
        assert!(matches!(read_layer(&mut fake, LayerId::Main), Err(DeviceError::BadReply(_))));
    }

    #[test]
    fn read_works_with_or_without_status_echo() {
        for echo in [true, false] {
            for status in [0, 1] {
                let mut fake = FakeKeyboard::new();
                fake.main[0][4..8].copy_from_slice(&[3, 0xE2, 0, 0]);
                fake.status_echo = echo;
                fake.status = status;
                assert_eq!(read_layer(&mut fake, LayerId::Main).unwrap(), Layer::from_packets(&fake.main), "echo {echo} status {status}");
            }
        }
    }

    #[test]
    fn read_fails_when_end_is_not_confirmed() {
        let mut fake = FakeKeyboard::new();
        fake.status_echo = false;
        fake.main[0][..4].copy_from_slice(&[4, 0x10, 0, 1]); // data that looks like an echo makes the read fall one short
        assert!(matches!(read_layer(&mut fake, LayerId::Main), Err(DeviceError::BadReply(_))));
    }

    #[test]
    fn begin_recovers_from_stuck_session() {
        let mut fake = FakeKeyboard::new();
        fake.stuck = true;
        read_layer(&mut fake, LayerId::Main).unwrap();
        let cmds: Vec<u8> = fake.sent.iter().map(|p| p[1]).collect();
        assert_eq!(cmds, [0x18, 0x02, 0x18, 0x10, 0x02]);
    }

    #[test]
    fn writes_fail_when_the_keyboard_refuses() {
        let progress = AtomicU32::new(0);
        let chunk = Box::new([0u8; CHUNK]);
        let m = Macro { name: "m".into(), events: vec![MacroEvent { usage: 4, down: true, delay_ms: 10 }], mode: 0, count: 0, even: None };
        type Write<'a> = &'a dyn Fn(&mut FakeKeyboard) -> Result<(), DeviceError>;
        let attempts: [Write; 5] = [
            &|f| write_layer(f, LayerId::Main, &Layer::defaults()),
            &|f| write_lighting(f, &Lighting::default_for(10)),
            &|f| write_macros(f, std::slice::from_ref(&m)),
            &|f| set_clock(f, LocalTime { year: 2026, month: 12, day: 25, hour: 17, minute: 0, second: 0, weekday: 5 }),
            &|f| upload_screen(f, std::slice::from_ref(&chunk), &progress),
        ];
        for (i, attempt) in attempts.iter().enumerate() {
            let mut fake = FakeKeyboard::new();
            fake.status = 0xFF;
            assert!(matches!(attempt(&mut fake), Err(DeviceError::BadReply(_))), "write {i} reported success");
            assert_eq!(fake.sent.last().unwrap()[1], proto::END, "write {i} left the session open");
            assert!(fake.lighting.is_none() && fake.clock.is_none() && fake.macros.is_empty() && fake.screen.is_empty(), "write {i} sent its data");
        }
    }

    #[test]
    fn write_layer_fails_cleanly_when_device_disappears() {
        let mut fake = FakeKeyboard::new();
        fake.fail_after = Some(5);
        assert_eq!(write_layer(&mut fake, LayerId::Main, &sample_layer()), Err(DeviceError::Disconnected));
    }

    #[test]
    fn reading_a_layer_counts_its_nine_packets() {
        let (mut fake, took) = (FakeKeyboard::new(), AtomicU32::new(1));
        read_layer_counting(&mut fake, LayerId::Main, &took).unwrap();
        assert_eq!(took.load(Ordering::Relaxed), 10);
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
        let m = Macro { name: "a".into(), events: vec![MacroEvent { usage: 4, down: true, delay_ms: 20 }], mode: 0, count: 0, even: None };
        write_macros(&mut fake, std::slice::from_ref(&m)).unwrap();
        let packets = crate::proto::macros::macro_packets(&[m]);
        assert_eq!(fake.sent[0], command(0x19, 0));
        assert_eq!(fake.sent[1], command(0x15, packets.len() as u8));
        assert_eq!(fake.macros, packets);
        assert_eq!(*fake.sent.last().unwrap(), command(0x02, 0));
    }

    #[test]
    fn write_macros_refuses_more_than_the_count_byte_holds() {
        let mut fake = FakeKeyboard::new();
        let full = Macro { name: "m".into(), events: vec![MacroEvent { usage: 4, down: true, delay_ms: 20 }; 60], mode: 0, count: 0, even: None };
        let err = write_macros(&mut fake, &vec![full; 40]).unwrap_err();
        assert!(err.to_string().contains("too much"), "{err}");
        assert!(fake.sent.is_empty(), "nothing goes to the keyboard");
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
    fn info_leaves_session_clean() {
        let mut fake = FakeKeyboard::new();
        fake.main[0][4..8].copy_from_slice(&[3, 0xE2, 0, 0]);
        read_info(&mut fake).unwrap();
        assert_eq!(read_layer(&mut fake, LayerId::Main).unwrap(), Layer::from_packets(&fake.main));
    }

    #[test]
    fn info_reads_version() {
        let mut fake = FakeKeyboard::new();
        assert_eq!(read_info(&mut fake).unwrap(), "V100");
        let cmds: Vec<u8> = fake.sent.iter().map(|p| p[1]).collect();
        assert_eq!(cmds, [0x18, 0x05, 0x02]);
    }
}
