//! Talking to the real keyboard (hidapi) or a fake one.

pub mod fake;
pub mod transport;

pub use transport::{DeviceError, HidTransport, Transport, open};
