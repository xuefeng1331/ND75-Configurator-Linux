//! The ND75's configuration protocol, as the website (nd75.chilkey.com) speaks it. No I/O here.

pub mod codes;
pub mod keymap;
pub mod layout;
pub mod lighting;
pub mod macros;
pub mod screen;

pub use keymap::{Action, Layer, LayerId};
pub use layout::{KEYS, PhysKey};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// 0 = Sunday
    pub weekday: u8,
}

pub fn local_now() -> LocalTime {
    // SAFETY: localtime_r only writes into the tm we own.
    let tm = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    };
    LocalTime {
        year: (tm.tm_year + 1900) as u16,
        month: (tm.tm_mon + 1) as u8,
        day: tm.tm_mday as u8,
        hour: tm.tm_hour as u8,
        minute: tm.tm_min as u8,
        second: tm.tm_sec as u8,
        weekday: tm.tm_wday as u8,
    }
}

/// The `04 28` data packet.
pub fn clock_packet(t: LocalTime) -> Packet {
    let mut p = [0u8; 64];
    p[..11].copy_from_slice(&[0, 1, 0x5A, (t.year % 100) as u8, t.month, t.day, t.hour, t.minute, t.second, 0, t.weekday]);
    p[62] = 0xAA;
    p[63] = 0x55;
    p
}

/// Firmware version from the `04 05` data reply, built the way the website builds it (JS string joining).
pub fn parse_version(reply: &Packet) -> String {
    format!("V{}{}", reply[9] as u32 * 10, reply[8])
}

/// Every control-interface report is 64 bytes.
pub type Packet = [u8; 64];

pub const START: u8 = 0x18;
pub const END: u8 = 0x02;
pub const INFO: u8 = 0x05;
pub const INFO_END: u8 = 0xF0;
pub const READ_MAIN: u8 = 0x10;
pub const READ_FN: u8 = 0x26;
pub const WRITE_MAIN: u8 = 0x11;
pub const WRITE_FN: u8 = 0x27;
pub const WRITE_LIGHT: u8 = 0x13;
pub const MACRO_START: u8 = 0x19;
pub const WRITE_MACROS: u8 = 0x15;
pub const CLOCK: u8 = 0x28;
pub const SCREEN: u8 = 0x72;

/// `04 <cmd>` with the number of data packets that follow in byte 8.
pub fn command(cmd: u8, count: u8) -> Packet {
    let mut p = [0u8; 64];
    p[0] = 0x04;
    p[1] = cmd;
    p[8] = count;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_packet_layout() {
        let t = LocalTime { year: 2026, month: 12, day: 25, hour: 21, minute: 47, second: 5, weekday: 5 };
        let p = clock_packet(t);
        assert_eq!(p[..11], [0, 1, 0x5A, 26, 12, 25, 21, 47, 5, 0, 5]);
        assert_eq!(p[62..64], [0xAA, 0x55]);
        assert!(p[11..62].iter().all(|&b| b == 0));
    }

    #[test]
    fn version_text() {
        let mut r = [0u8; 64];
        // The website joins strings: "V" + r[9]*10 + r[8]. The real ND75 sends 01 01 and shows V101.
        r[8] = 1;
        r[9] = 1;
        assert_eq!(parse_version(&r), "V101");
        r[8] = 0;
        r[9] = 2;
        assert_eq!(parse_version(&r), "V200");
    }

    #[test]
    fn local_now_is_sane() {
        let t = local_now();
        assert!(t.year >= 2026 && (1..=12).contains(&t.month) && t.weekday < 7);
    }
    #[test]
    fn command_layout() {
        let p = super::command(super::WRITE_MAIN, 9);
        assert_eq!(p[..9], [4, 0x11, 0, 0, 0, 0, 0, 0, 9]);
        assert!(p[9..].iter().all(|&b| b == 0));
    }
}
