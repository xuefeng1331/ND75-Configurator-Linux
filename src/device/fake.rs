//! A keyboard in memory that answers like the ND75, for tests.

use std::collections::VecDeque;

use super::{DeviceError, Transport};
use crate::proto::screen::CHUNK;
use crate::proto::{self, Packet};

pub struct FakeKeyboard {
    pub sent: Vec<Packet>,
    pub screen: Vec<Box<[u8; CHUNK]>>,
    pub main: [Packet; 9],
    pub fn_: [Packet; 9],
    pub lighting: Option<Packet>,
    pub clock: Option<Packet>,
    pub macros: Vec<Packet>,
    /// Byte 3 of every command reply: 0 busy (what the real echo usually says), 1 OK, 0xFF refused.
    pub status: u8,
    /// Whether a read command's status echo is still waiting when the host reads (on the real keyboard it's a race).
    pub status_echo: bool,
    /// Set when END arrives before all read data was taken; then everything is refused until the next END.
    pub stuck: bool,
    /// Fail with `Disconnected` once this many reports have gone out.
    pub fail_after: Option<usize>,
    replies: VecDeque<Packet>,
    /// (command, packets still expected) while a write's data packets arrive.
    expecting: Option<(u8, usize)>,
}

impl FakeKeyboard {
    pub fn new() -> FakeKeyboard {
        FakeKeyboard {
            sent: Vec::new(),
            screen: Vec::new(),
            main: [[0; 64]; 9],
            fn_: [[0; 64]; 9],
            lighting: None,
            clock: None,
            macros: Vec::new(),
            status: 1,
            status_echo: true,
            stuck: false,
            fail_after: None,
            replies: VecDeque::new(),
            expecting: None,
        }
    }

    fn reply(&mut self, cmd: u8) {
        self.reply_with(cmd, if self.stuck { 0xFF } else { self.status });
    }

    fn reply_with(&mut self, cmd: u8, status: u8) {
        let mut r = [0u8; 64];
        r[0] = 4;
        r[1] = cmd;
        r[3] = status;
        self.replies.push_back(r);
    }

    fn check_alive(&self) -> Result<(), DeviceError> {
        match self.fail_after {
            Some(n) if self.sent.len() + self.screen.len() >= n => Err(DeviceError::Disconnected),
            _ => Ok(()),
        }
    }

    fn data(&mut self, cmd: u8, left: usize, p: &Packet) {
        match cmd {
            proto::WRITE_MAIN => self.main[9 - left] = *p,
            proto::WRITE_FN => self.fn_[9 - left] = *p,
            proto::WRITE_LIGHT => self.lighting = Some(*p),
            proto::CLOCK => {
                self.clock = Some(*p);
                self.reply(cmd); // the website reads once after the clock data
            }
            _ => self.macros.push(*p),
        }
        self.expecting = (left > 1).then_some((cmd, left - 1));
    }
}

impl Transport for FakeKeyboard {
    fn send(&mut self, p: &Packet) -> Result<(), DeviceError> {
        self.check_alive()?;
        self.sent.push(*p);
        if let Some((cmd, left)) = self.expecting {
            self.data(cmd, left, p);
            return Ok(());
        }
        let (cmd, count) = (p[1], p[8] as usize);
        if cmd == proto::END {
            let unread = !self.replies.is_empty();
            self.replies.clear();
            let status = if unread && !self.stuck { 0 } else { 1 };
            self.stuck = !self.stuck && unread;
            self.reply_with(cmd, status);
            return Ok(());
        }
        self.replies.clear(); // one reply slot: a new command replaces whatever was waiting
        let refused = self.stuck || self.status == 0xFF;
        let is_read = matches!(cmd, proto::READ_MAIN | proto::READ_FN | proto::INFO);
        if !is_read || self.status_echo || refused {
            self.reply(cmd);
        }
        if refused {
            return Ok(());
        }
        match cmd {
            proto::READ_MAIN => self.replies.extend(self.main),
            proto::READ_FN => self.replies.extend(self.fn_),
            proto::INFO => {
                // Like the real ND75: the version packet, then an empty one; both must be read.
                let mut v = [0u8; 64];
                v[8] = 0;
                v[9] = 1;
                self.replies.push_back(v);
                self.replies.push_back([0; 64]);
            }
            proto::WRITE_MAIN | proto::WRITE_FN | proto::WRITE_LIGHT | proto::CLOCK | proto::WRITE_MACROS if count > 0 => {
                self.expecting = Some((cmd, count));
            }
            _ => {}
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Packet, DeviceError> {
        self.check_alive()?;
        self.replies.pop_front().ok_or_else(|| DeviceError::BadReply("no reply waiting".into()))
    }

    fn send_screen(&mut self, chunk: &[u8; CHUNK]) -> Result<(), DeviceError> {
        self.check_alive()?;
        self.screen.push(Box::new(*chunk));
        Ok(())
    }

    fn wait_screen_ack(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Transport;
    use crate::proto::{command, READ_MAIN, START};

    #[test]
    fn fake_serves_layer_after_read_command() {
        let mut fake = FakeKeyboard::new();
        fake.main[0][4] = 2;
        fake.send(&command(START, 0)).unwrap();
        fake.recv().unwrap();
        fake.send(&command(READ_MAIN, 9)).unwrap();
        assert_eq!(fake.recv().unwrap()[3], 1);
        for i in 0..9 {
            assert_eq!(fake.recv().unwrap(), fake.main[i]);
        }
    }

    #[test]
    fn fake_fails_after_limit() {
        let mut fake = FakeKeyboard::new();
        fake.fail_after = Some(1);
        fake.send(&command(START, 0)).unwrap();
        assert_eq!(fake.send(&command(START, 0)), Err(crate::device::DeviceError::Disconnected));
    }
}
