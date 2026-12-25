//! The worker thread: newest frame in, serial data out.
use crate::adalight::encode;
use crate::bars::BarDetector;
use crate::color::Adjuster;
use crate::config::{Config, Rect, Rgb};
use crate::effects::Player;
use crate::layout::resolve;
use crate::music::{Listener, WINDOW};
use crate::sample::{Area, Frame, sample};
use crate::smooth::Smoother;
use serialport::{ClearBuffer, SerialPort, TTYPort};
use std::io::{ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(2);
const WRITE_TIMEOUT: Duration = Duration::from_millis(200);
/// Music needs quicker steps than the smoothing rate gives.
const MUSIC_TICK: Duration = Duration::from_millis(15);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Off,
    Screen,
    Color(Rgb),
    Effect,
    Music,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(i32)]
pub enum Status {
    NoPort = 0,
    Connected = 1,
    Busy = 2,
    Error = 3,
}

struct Owned {
    data: Vec<u8>,
    width: usize,
    height: usize,
    stride: usize,
}

struct State {
    config: Config,
    config_version: u64,
    port: Option<String>,
    port_version: u64,
    mode: Mode,
    test: Option<Vec<Rgb>>,
    incoming: Option<Owned>,
    sound: Vec<f32>,
    status: Status,
    leds: Vec<Rgb>,
    stop: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Engine {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                config: Config::default(),
                config_version: 1,
                port: None,
                port_version: 1,
                mode: Mode::Off,
                test: None,
                incoming: None,
                sound: vec![],
                status: Status::NoPort,
                leds: vec![],
                stop: false,
            }),
            wake: Condvar::new(),
        });
        let worker = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("backlight-engine".into())
            .spawn(move || Worker::new().run(&worker))
            .ok();
        Self { shared, thread: Mutex::new(thread) }
    }

    fn change(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.shared.lock());
        self.shared.wake.notify_one();
    }

    /// Expects a config from `Config::parse`.
    pub fn set_config(&self, c: Config) {
        self.change(|s| {
            s.config = c;
            s.config_version += 1;
        });
    }

    pub fn set_port(&self, p: Option<String>) {
        self.change(|s| {
            if s.port != p {
                s.status = if p.is_none() { Status::NoPort } else { s.status };
                s.port = p;
                s.port_version += 1;
            }
        });
    }

    pub fn set_mode(&self, m: Mode) {
        self.change(|s| s.mode = m);
    }

    /// Raw colours that replace the picture until cleared.
    pub fn set_test(&self, leds: Option<Vec<Rgb>>) {
        self.change(|s| s.test = leds);
    }

    /// Copies the frame. Only the newest one is kept.
    pub fn push_frame(&self, f: &Frame) {
        if !f.valid() {
            return;
        }
        let owned = Owned { data: f.data.to_vec(), width: f.width, height: f.height, stride: f.stride };
        self.shared.lock().incoming = Some(owned);
    }

    /// Sound at `music::RATE`, one channel. Only the newest part is kept.
    pub fn push_audio(&self, samples: &[f32]) {
        let mut s = self.shared.lock();
        if s.mode == Mode::Music {
            s.sound.extend_from_slice(&samples[samples.len().saturating_sub(WINDOW)..]);
            let extra = s.sound.len().saturating_sub(WINDOW);
            s.sound.drain(..extra);
        }
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status
    }

    pub fn leds(&self) -> Vec<Rgb> {
        self.shared.lock().leds.clone()
    }

    /// Turns the strip off, lets go of the port and ends the thread. Safe to repeat.
    pub fn stop(&self) {
        self.change(|s| s.stop = true);
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(t) = thread {
            let _ = t.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Worker {
    config: Config,
    config_version: u64,
    port_version: u64,
    path: Option<String>,
    port: Option<TTYPort>,
    retry_at: Instant,
    /// Why the port is not open, kept while waiting to try again.
    failure: Status,
    layout: Vec<Option<Rect>>,
    adjuster: Adjuster,
    smoother: Smoother,
    bars: BarDetector,
    effect: Player,
    music: Listener,
    frame: Option<Owned>,
    shown: Vec<Rgb>,
    unsent: bool,
    sent_at: Option<Instant>,
    buffer: Vec<u8>,
    started: Instant,
}

impl Worker {
    fn new() -> Self {
        let config = Config::default();
        Self {
            config_version: 0,
            port_version: 0,
            path: None,
            port: None,
            retry_at: Instant::now(),
            failure: Status::Error,
            layout: vec![],
            adjuster: Adjuster::new(&config.color),
            smoother: Smoother::new(&config.smoothing),
            bars: BarDetector::new(&config.bars),
            effect: Player::new(&config.effect),
            music: Listener::new(&config.music),
            frame: None,
            shown: vec![],
            unsent: false,
            sent_at: None,
            buffer: vec![],
            started: Instant::now(),
            config,
        }
    }

    fn run(mut self, shared: &Shared) {
        loop {
            let (mode, test, sound);
            {
                let mut s = shared.lock();
                if s.stop {
                    drop(s);
                    self.close();
                    return;
                }
                if s.incoming.is_some() {
                    self.frame = s.incoming.take();
                }
                (mode, test, sound) = (s.mode, s.test.clone(), std::mem::take(&mut s.sound));
                let config = (s.config_version != self.config_version).then(|| s.config.clone());
                self.config_version = s.config_version;
                let port = (s.port_version != self.port_version).then(|| s.port.clone());
                self.port_version = s.port_version;
                drop(s);
                if let Some(c) = config {
                    self.apply(c);
                }
                if let Some(p) = port {
                    self.close();
                    self.path = p;
                    self.retry_at = Instant::now();
                }
            }

            self.compute(mode, test, &sound);
            let status = self.send();

            let mut s = shared.lock();
            s.leds.clone_from(&self.shown);
            // A port change made meanwhile is handled, and reported, on the next pass.
            if s.port_version == self.port_version {
                s.status = status;
            }
            let changed = s.stop || s.config_version != self.config_version || s.port_version != self.port_version;
            if !changed && s.mode == mode {
                let tick = Duration::from_millis(1000 / self.config.smoothing.hz as u64);
                let tick = if mode == Mode::Music { tick.min(MUSIC_TICK) } else { tick };
                drop(shared.wake.wait_timeout(s, tick));
            }
        }
    }

    fn apply(&mut self, c: Config) {
        if c.device.speed != self.config.device.speed {
            self.close();
            self.retry_at = Instant::now();
        }
        if c.smoothing != self.config.smoothing {
            self.smoother = Smoother::new(&c.smoothing);
        }
        if c.bars != self.config.bars {
            self.bars = BarDetector::new(&c.bars);
        }
        self.effect.set(&c.effect);
        self.music.set(&c.music);
        self.adjuster = Adjuster::new(&c.color);
        self.layout = resolve(&c.layout);
        self.unsent = true;
        self.config = c;
    }

    /// Works out the colours to show.
    fn compute(&mut self, mode: Mode, test: Option<Vec<Rgb>>, sound: &[f32]) {
        let now = self.started.elapsed().as_millis() as u64;
        if test.is_some() || mode != Mode::Effect {
            self.effect.pause();
        }
        if test.is_some() || mode == Mode::Off {
            let leds = test.unwrap_or_else(|| vec![[0; 3]; self.layout.len()]);
            self.show_now(leds, now);
            return;
        }
        let mut target = vec![];
        match (mode, &self.frame) {
            (Mode::Screen, Some(o)) => {
                let f = Frame { data: &o.data, width: o.width, height: o.height, stride: o.stride };
                let area = self.bars.update(&f, crop(&self.config, o.width, o.height));
                sample(&f, area, &self.layout, self.config.color.mapping, &mut target);
            }
            (Mode::Color(c), _) => target.extend(self.layout.iter().map(|l| l.map_or([0; 3], |_| c))),
            (Mode::Effect, _) => target = self.effect.render(now, &self.layout),
            (Mode::Music, _) => target = self.music.render(now, sound, &self.layout),
            _ => target.resize(self.layout.len(), [0; 3]),
        }
        self.adjuster.apply(&mut target);
        for (t, l) in target.iter_mut().zip(&self.layout) {
            if l.is_none() {
                *t = [0; 3]; // The minimum backlight level must not light these.
            }
        }
        if mode == Mode::Music {
            // Smoothing would blur the beat; the listener has its own fade.
            self.show_now(target, now);
            return;
        }
        self.smoother.set_target(&target, now);
        if let Some(leds) = self.smoother.tick(now) {
            self.show(leds);
        }
    }

    /// Shows a picture without smoothing. Smoothing carries on from it later.
    fn show_now(&mut self, leds: Vec<Rgb>, now: u64) {
        self.smoother = Smoother::new(&self.config.smoothing);
        self.smoother.set_target(&leds, now);
        self.smoother.tick(now);
        self.show(leds);
    }

    fn show(&mut self, leds: Vec<Rgb>) {
        if self.shown != leds {
            self.shown = leds;
            self.unsent = true;
        }
    }

    fn send(&mut self) -> Status {
        let Some(path) = &self.path else { return Status::NoPort };
        if self.port.is_none() {
            if Instant::now() < self.retry_at {
                return self.failure;
            }
            let open = serialport::new(path, self.config.device.speed).timeout(Duration::from_millis(5)).open_native();
            match open {
                Ok(p) => {
                    // A controller that stops reading must never block this thread.
                    unsafe { libc::fcntl(p.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
                    self.port = Some(p);
                    self.unsent = true;
                    self.sent_at = None;
                }
                Err(e) => {
                    self.retry_at = Instant::now() + RETRY;
                    let busy = e.description.to_lowercase().contains("busy");
                    self.failure = if busy { Status::Busy } else { Status::Error };
                    return self.failure;
                }
            }
        }
        let since = self.sent_at.map_or(Duration::MAX, |t| t.elapsed());
        let ms = |v: u32| Duration::from_millis(v as u64);
        let due = self.unsent && since >= ms(self.config.device.latch_ms);
        if due || since >= ms(self.config.device.rewrite_ms) {
            let leds = std::mem::take(&mut self.shown);
            let ok = self.write(&leds);
            self.shown = leds;
            if !ok {
                self.abandon();
                self.retry_at = Instant::now() + RETRY;
                self.failure = Status::Error;
                return Status::Error;
            }
            self.unsent = false;
            self.sent_at = Some(Instant::now());
        }
        Status::Connected
    }

    fn write(&mut self, leds: &[Rgb]) -> bool {
        let d = &self.config.device;
        encode(leds, d.total, d.order, &mut self.buffer);
        let Some(port) = &mut self.port else { return false };
        let give_up = Instant::now() + WRITE_TIMEOUT + send_time(self.buffer.len(), d.speed);
        let mut rest = &self.buffer[..];
        while !rest.is_empty() {
            match port.write(rest) {
                Ok(n) if n > 0 => rest = &rest[n..],
                Err(e) if !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    return false;
                }
                _ if Instant::now() > give_up => return false,
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        true
    }

    /// Drops a broken port. Clearing first keeps the close from waiting on unsent data.
    fn abandon(&mut self) {
        if let Some(p) = self.port.take() {
            let _ = p.clear(ClearBuffer::Output);
        }
    }

    /// Turns the strip off and lets go of the port.
    fn close(&mut self) {
        if self.port.is_some() {
            // Let the controller latch the previous frame first.
            let latch = Duration::from_millis(self.config.device.latch_ms as u64);
            if let Some(t) = self.sent_at {
                std::thread::sleep(latch.saturating_sub(t.elapsed()).min(Duration::from_millis(100)));
            }
            if self.write(&[]) {
                let time = send_time(self.buffer.len(), self.config.device.speed) + Duration::from_millis(20);
                std::thread::sleep(time);
            }
        }
        self.abandon();
    }
}

/// Ten bits per byte. Speed 0 is a simulated port.
fn send_time(bytes: usize, speed: u32) -> Duration {
    let speed = if speed == 0 { 1_000_000 } else { speed.max(9600) };
    Duration::from_millis((bytes as u64 * 10_000 / speed as u64).min(600))
}

fn crop(c: &Config, w: usize, h: usize) -> Area {
    let k = &c.capture.crop;
    let px = |f: f32, n: usize| (f * n as f32).round() as usize;
    let (x, y) = (px(k.left, w).min(w - 1), px(k.top, h).min(h - 1));
    Area {
        x,
        y,
        w: (w - x).saturating_sub(px(k.right, w)).max(1),
        h: (h - y).saturating_sub(px(k.bottom, h)).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_port_is_reported_until_the_next_try() {
        let mut w = Worker::new();
        w.path = Some("/dev/cu.somewhere".into());
        w.failure = Status::Busy;
        w.retry_at = Instant::now() + RETRY;
        assert_eq!(w.send(), Status::Busy);
    }
}
