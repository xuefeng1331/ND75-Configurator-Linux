//! The one thread that talks to the keyboard. The UI sends it jobs and awaits the replies.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};

use iced::futures::channel::oneshot;

use crate::device::{self, DeviceError, HidTransport, ops};
use crate::proto::lighting::Lighting;
use crate::proto::macros::Macro;
use crate::proto::screen::CHUNK;
use crate::proto::{Layer, LayerId, local_now};

// Holds whole key layers (~0.9 KB), moved once per user action: boxing them buys nothing.
#[allow(clippy::large_enum_variant)]
pub enum Job {
    Probe,
    ReadAll,
    WriteLayer(LayerId, Layer),
    WriteLighting(Lighting),
    SetClock,
    WriteMacros(Vec<Macro>),
    Upload(Vec<Box<[u8; CHUNK]>>),
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Reply {
    Status(Conn),
    Layers { main: Result<Layer, DeviceError>, fn_: Result<Layer, DeviceError> },
    Done(Result<(), DeviceError>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conn {
    Connected { version: String },
    Missing,
    NoPermission,
}

#[derive(Clone)]
pub struct Worker {
    jobs: mpsc::Sender<(Job, oneshot::Sender<Reply>)>,
    /// Chunks sent so far by the running picture upload.
    pub progress: Arc<AtomicU32>,
    /// What has been read of the keyboard: 1 for its name, then every packet of its two layers.
    pub read: Arc<AtomicU32>,
}

impl Worker {
    pub fn start() -> Worker {
        let (jobs, inbox) = mpsc::channel::<(Job, oneshot::Sender<Reply>)>();
        let progress = Arc::new(AtomicU32::new(0));
        let read = Arc::new(AtomicU32::new(0));
        let (shared, taken) = (progress.clone(), read.clone());
        std::thread::spawn(move || {
            // The open keyboard and its firmware version.
            let mut keyboard: Option<(HidTransport, String)> = None;
            for (job, answer) in inbox {
                let reply = run(&mut keyboard, job, &shared, &taken);
                let _ = answer.send(reply);
            }
        });
        Worker { jobs, progress, read }
    }

    pub fn request(&self, job: Job) -> impl Future<Output = Reply> + use<> {
        let (tx, rx) = oneshot::channel();
        let _ = self.jobs.send((job, tx));
        async move { rx.await.unwrap_or(Reply::Done(Err(DeviceError::Disconnected))) }
    }
}

fn run(keyboard: &mut Option<(HidTransport, String)>, job: Job, progress: &AtomicU32, read: &AtomicU32) -> Reply {
    if let Job::Probe = job {
        return Reply::Status(probe(keyboard));
    }
    let Some((t, _)) = keyboard.as_mut() else {
        return match job {
            Job::ReadAll => Reply::Layers { main: Err(DeviceError::NotFound), fn_: Err(DeviceError::NotFound) },
            _ => Reply::Done(Err(DeviceError::NotFound)),
        };
    };
    let reply = match job {
        Job::Probe => unreachable!(),
        Job::ReadAll => {
            read.store(1, Ordering::Relaxed);
            let main = ops::read_layer_counting(t, LayerId::Main, read);
            let fn_ = if main == Err(DeviceError::Disconnected) { Err(DeviceError::Disconnected) } else { ops::read_layer_counting(t, LayerId::Fn, read) };
            Reply::Layers { main, fn_ }
        }
        Job::WriteLayer(id, layer) => Reply::Done(ops::write_layer(t, id, &layer)),
        Job::WriteLighting(l) => Reply::Done(ops::write_lighting(t, &l)),
        Job::SetClock => Reply::Done(ops::set_clock(t, local_now())),
        Job::WriteMacros(m) => Reply::Done(ops::write_macros(t, &m)),
        Job::Upload(chunks) => Reply::Done(ops::upload_screen(t, &chunks, progress)),
    };
    let lost = match &reply {
        Reply::Layers { main, fn_ } => [main, fn_].iter().any(|r| r.as_ref().err() == Some(&DeviceError::Disconnected)),
        Reply::Done(r) => r.as_ref().err() == Some(&DeviceError::Disconnected),
        Reply::Status(_) => false,
    };
    if lost {
        *keyboard = None;
    }
    reply
}

/// While connected this only checks the USB device list, so idle probing never talks to the keyboard.
fn probe(keyboard: &mut Option<(HidTransport, String)>) -> Conn {
    if let Some((_, version)) = keyboard {
        if device::present() {
            return Conn::Connected { version: version.clone() };
        }
        *keyboard = None;
    }
    match device::open() {
        Ok((mut t, _name)) => match ops::read_info(&mut t) {
            Ok(version) => {
                *keyboard = Some((t, version.clone()));
                Conn::Connected { version }
            }
            Err(_) => Conn::Missing,
        },
        Err(DeviceError::NoPermission) => Conn::NoPermission,
        Err(_) => Conn::Missing,
    }
}
