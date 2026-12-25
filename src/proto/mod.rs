//! The ND75's configuration protocol, as the website (nd75.chilkey.com) speaks it. No I/O here.

pub mod codes;
pub mod keymap;
pub mod layout;

pub use keymap::{Action, Layer, LayerId};
pub use layout::{KEYS, PhysKey};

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
    #[test]
    fn command_layout() {
        let p = super::command(super::WRITE_MAIN, 9);
        assert_eq!(p[..9], [4, 0x11, 0, 0, 0, 0, 0, 0, 9]);
        assert!(p[9..].iter().all(|&b| b == 0));
    }
}
