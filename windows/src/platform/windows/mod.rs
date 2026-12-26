mod capture;
mod devices;
mod events;
mod sound;
mod system;

pub use devices::*;
pub use events::*;
pub use system::*;

use super::Recording;
use backlight_engine::engine::Engine;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::Duration;

/// Told to a recording thread and back.
#[derive(Default)]
pub struct Signals {
    stop: AtomicBool,
    failed: AtomicBool,
}
impl Signals {
    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    fn works(&self) {
        self.failed.store(false, Relaxed);
    }
}

/// Records on its own thread until dropped. Starts over by itself after a failure.
pub struct Recorder {
    signals: Arc<Signals>,
    thread: Option<JoinHandle<()>>,
}
impl Recorder {
    pub fn start(recording: Recording, engine: Arc<Engine>) -> Self {
        let signals = Arc::new(Signals::default());
        let s = Arc::clone(&signals);
        let thread = std::thread::spawn(move || {
            while !s.stopped() {
                let ended = match &recording {
                    Recording::Picture { display, fps, width } => capture::record(display, *fps, *width, &engine, &s),
                    Recording::Sound => sound::record(&engine, &s),
                };
                if ended.is_err() {
                    s.failed.store(true, Relaxed);
                    // Windows needs a moment after a display or sound device changes.
                    std::thread::park_timeout(Duration::from_millis(300));
                }
            }
        });
        Self { signals, thread: Some(thread) }
    }
    pub fn failed(&self) -> bool {
        self.signals.failed.load(Relaxed)
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.signals.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}
