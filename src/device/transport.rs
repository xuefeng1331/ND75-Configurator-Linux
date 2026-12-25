//! The two HID interfaces of the ND75, behind a small trait so tests can use a fake.

use std::fmt;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::proto::Packet;
use crate::proto::screen::CHUNK;

pub const VID: u16 = 0x36B5;
pub const PID: u16 = 0x2BA7;
const CONTROL_PAGE: u16 = 0xFF13;
const SCREEN_PAGE: u16 = 0xFF68;

pub trait Transport {
    fn send(&mut self, p: &Packet) -> Result<(), DeviceError>;
    fn recv(&mut self) -> Result<Packet, DeviceError>;
    fn send_screen(&mut self, chunk: &[u8; CHUNK]) -> Result<(), DeviceError>;
    fn wait_screen_ack(&mut self) -> Result<(), DeviceError>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeviceError {
    NotFound,
    NoPermission,
    Disconnected,
    BadReply(String),
    /// Refused before sending: the macros don't fit the keyboard's macro command.
    TooMuchMacroData,
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DeviceError::NotFound => write!(f, "Plug in your ND75 with the USB cable (the app can't reach it over wireless)"),
            DeviceError::NoPermission => write!(f, "Linux won't let the app open the keyboard yet"),
            DeviceError::Disconnected => write!(f, "The keyboard was disconnected"),
            DeviceError::BadReply(why) => write!(f, "The keyboard answered unexpectedly: {why}"),
            DeviceError::TooMuchMacroData => write!(f, "There's too much macro data for the keyboard. Delete some macros or shorten them"),
        }
    }
}

pub struct HidTransport {
    control: HidDevice,
    screen: Option<HidDevice>,
}

/// Finds the ND75 by its usage pages (hidraw numbers change between boots) and opens both interfaces.
pub fn open() -> Result<(HidTransport, String), DeviceError> {
    let api = HidApi::new().map_err(|e| DeviceError::BadReply(e.to_string()))?;
    let ours = || api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == PID);
    let control = ours().find(|d| d.usage_page() == CONTROL_PAGE).ok_or(DeviceError::NotFound)?;
    let name = control.product_string().unwrap_or("ND75").to_string();
    let control_dev = open_one(&api, control)?;
    let screen = match ours().find(|d| d.usage_page() == SCREEN_PAGE) {
        Some(info) => Some(open_one(&api, info)?),
        None => None,
    };
    Ok((HidTransport { control: control_dev, screen }, name))
}

/// Whether the keyboard's control interface is still plugged in. Lists USB devices only; sends the keyboard nothing.
pub fn present() -> bool {
    HidApi::new().is_ok_and(|api| api.device_list().any(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == CONTROL_PAGE))
}

fn open_one(api: &HidApi, info: &DeviceInfo) -> Result<HidDevice, DeviceError> {
    info.open_device(api).map_err(|e| {
        // hidapi's message is vague; asking the OS directly tells a missing udev rule apart.
        let path = info.path().to_string_lossy().into_owned();
        match std::fs::OpenOptions::new().read(true).write(true).open(&path) {
            Err(io) if io.kind() == std::io::ErrorKind::PermissionDenied => DeviceError::NoPermission,
            _ => DeviceError::BadReply(e.to_string()),
        }
    })
}

impl Transport for HidTransport {
    fn send(&mut self, p: &Packet) -> Result<(), DeviceError> {
        let mut buf = [0u8; 65]; // report ID 0, then the packet
        buf[1..].copy_from_slice(p);
        self.control.send_feature_report(&buf).map_err(|_| DeviceError::Disconnected)
    }

    fn recv(&mut self) -> Result<Packet, DeviceError> {
        let mut buf = [0u8; 65];
        let n = self.control.get_feature_report(&mut buf).map_err(|_| DeviceError::Disconnected)?;
        match n {
            65 => Ok(buf[1..].try_into().unwrap()),
            64 => Ok(buf[..64].try_into().unwrap()),
            _ => Err(DeviceError::BadReply(format!("short reply ({n} bytes)"))),
        }
    }

    fn send_screen(&mut self, chunk: &[u8; CHUNK]) -> Result<(), DeviceError> {
        let screen = self.screen.as_ref().ok_or_else(|| DeviceError::BadReply("no screen interface".into()))?;
        let mut buf = vec![0u8; CHUNK + 1];
        buf[1..].copy_from_slice(chunk);
        screen.write(&buf).map(|_| ()).map_err(|_| DeviceError::Disconnected)
    }

    fn wait_screen_ack(&mut self) -> Result<(), DeviceError> {
        let screen = self.screen.as_ref().ok_or_else(|| DeviceError::BadReply("no screen interface".into()))?;
        let mut buf = [0u8; 64];
        match screen.read_timeout(&mut buf, 2000) {
            Ok(n) if n > 0 => Ok(()),
            _ => Err(DeviceError::Disconnected),
        }
    }
}
