//! Talking to the real keyboard (hidapi) or a fake one.

#[cfg(test)]
pub mod fake;
pub mod ops;
pub mod transport;

pub use transport::{DeviceError, HidTransport, Transport, open, present};
