//! Drives the engine against a pseudo-terminal in place of the controller.
#![cfg(unix)]
use backlight_engine::{config::Config, engine::*, sample::Frame};
use std::ffi::CStr;
use std::time::{Duration, Instant};

struct Pty {
    master: i32,
    path: String,
}
impl Pty {
    fn new() -> Self {
        unsafe {
            let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
            assert!(master >= 0 && libc::grantpt(master) == 0 && libc::unlockpt(master) == 0);
            libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK);
            let path = CStr::from_ptr(libc::ptsname(master)).to_str().unwrap().to_owned();
            Self { master, path }
        }
    }
    fn read_for(&self, ms: u64) -> Vec<u8> {
        let (end, mut out, mut b) = (Instant::now() + Duration::from_millis(ms), vec![], [0u8; 4096]);
        while Instant::now() < end {
            let n = unsafe { libc::read(self.master, b.as_mut_ptr().cast(), b.len()) };
            if n > 0 {
                out.extend(&b[..n as usize]);
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        out
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        unsafe { libc::close(self.master) };
    }
}

fn engine(json: &str) -> Engine {
    let e = Engine::new();
    let mut c = Config::parse(json).unwrap();
    c.device.speed = 0;
    e.set_config(c);
    e
}
fn frames(bytes: &[u8]) -> Vec<&[u8]> {
    assert_eq!(bytes.len() % 456, 0, "whole frames only");
    let f: Vec<_> = bytes.chunks(456).collect();
    assert!(f.iter().all(|f| f[..6] == [0x41, 0x64, 0x61, 0, 0x95, 0xC0]));
    f
}
fn wait(e: &Engine, s: Status, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    while e.status() != s {
        assert!(Instant::now() < end, "still {:?}, wanted {s:?}", e.status());
        std::thread::sleep(Duration::from_millis(10));
    }
}
const PLAIN: &str = r#"{"smoothing":{"enabled":false}}"#;

#[test]
fn colour_repeat_off_shutdown() {
    let (pty, e) = (Pty::new(), engine(PLAIN));
    e.set_mode(Mode::Color([255, 0, 0]));
    e.set_port(Some(pty.path.clone()));
    let got = pty.read_for(500);
    let last = *frames(&got).last().unwrap();
    assert!(last[6..348].chunks(3).all(|c| c == [255, 0, 0]));
    assert!(last[348..].iter().all(|&b| b == 0));
    assert_eq!(e.status(), Status::Connected);
    assert!(!frames(&pty.read_for(1200)).is_empty());

    e.set_mode(Mode::Off);
    assert!(frames(&pty.read_for(300)).last().unwrap()[6..].iter().all(|&b| b == 0));

    e.set_mode(Mode::Color([0, 0, 255]));
    pty.read_for(300);
    let stop = std::thread::spawn(move || {
        let t = Instant::now();
        e.stop();
        t.elapsed()
    });
    let got = pty.read_for(800);
    assert!(stop.join().unwrap() < Duration::from_secs(1));
    assert!(frames(&got).last().unwrap()[6..].iter().all(|&b| b == 0));
}

#[test]
fn unplug_and_replug() {
    let (pty, e) = (Pty::new(), engine("{}"));
    e.set_mode(Mode::Color([255, 0, 0]));
    e.set_port(Some(pty.path.clone()));
    wait(&e, Status::Connected, 2);
    drop(pty);
    wait(&e, Status::Error, 3);
    // The system may hand out the same name again; then the 2 s retry picks it up.
    let pty = Pty::new();
    e.set_port(Some(pty.path.clone()));
    wait(&e, Status::Connected, 4);
    e.set_port(Some("/dev/cu.not-there".into()));
    wait(&e, Status::Error, 2);
    e.set_port(None);
    wait(&e, Status::NoPort, 2);
}

#[test]
fn stuck_controller_does_not_block() {
    let (pty, e) = (Pty::new(), engine(r#"{"smoothing":{"enabled":false},"device":{"latch_ms":0}}"#));
    e.set_port(Some(pty.path.clone()));
    let data = vec![200u8; 320 * 180 * 4];
    let mut worst = Duration::ZERO;
    for i in 0..60u8 {
        e.set_mode(Mode::Color([i, 255 - i, 0]));
        let t = Instant::now();
        e.push_frame(&Frame { data: &data, width: 320, height: 180, stride: 1280 });
        worst = worst.max(t.elapsed());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(worst < Duration::from_millis(5), "{worst:?}");
    let t = Instant::now();
    e.stop();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    drop(pty);
}

#[test]
fn newest_frame_wins_and_test_overrides() {
    let e = engine(r#"{"smoothing":{"enabled":false},"bars":{"enabled":false}}"#);
    e.set_mode(Mode::Screen);
    for i in 0..100u8 {
        // Last frame is pure red.
        let px = if i == 99 { [0, 0, 255, 255] } else { [255, i, 0, 255] };
        let data = px.repeat(64 * 36);
        e.push_frame(&Frame { data: &data, width: 64, height: 36, stride: 256 });
    }
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(e.leds(), vec![[255, 0, 0]; 114]);
    e.set_test(Some(vec![[1, 2, 3]]));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(e.leds(), [[1, 2, 3]]);
    e.set_test(None);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(e.leds()[0], [255, 0, 0]);
}

/// A long strip whose controller stops reading must not hang the app on quit.
#[test]
fn long_stuck_strip_still_quits() {
    let (pty, e) = (Pty::new(), engine(r#"{"device":{"total":2000}}"#));
    e.set_port(Some(pty.path.clone()));
    e.set_mode(Mode::Color([255, 0, 0]));
    std::thread::sleep(Duration::from_millis(500));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        e.stop();
        let _ = tx.send(());
    });
    assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok(), "still waiting for the strip");
}

#[test]
fn effects_reach_the_strip() {
    let e = engine(r#"{"smoothing":{"enabled":false},"effect":{"kind":"ledTest","speed":5}}"#);
    let pty = Pty::new();
    e.set_port(Some(pty.path.clone()));
    e.set_mode(Mode::Effect);
    let got = pty.read_for(700);
    for want in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        assert!(frames(&got).iter().any(|f| f[6..9] == want && f[345..348] == want && f[348..351] == [0; 3]));
    }
}

#[test]
fn music_reaches_the_strip_and_fades() {
    let e = engine("{}");
    let pty = Pty::new();
    e.set_port(Some(pty.path.clone()));
    e.set_mode(Mode::Music);
    std::thread::sleep(Duration::from_millis(100));
    let lit = |f: &[u8]| f[6..348].iter().any(|&b| b > 40);
    let (mut heard, mut at) = (vec![], 0);
    for _ in 0..40 {
        let s: Vec<f32> = (at..at + 960).map(|i| (i as f32 * 60.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        at += 960;
        e.push_audio(&s);
        heard.extend(pty.read_for(20));
    }
    heard.extend(pty.read_for(100));
    let f = frames(&heard);
    assert!(f.len() > 15, "only {} pictures", f.len());
    assert!(lit(f.last().unwrap()) && f.iter().all(|f| f[348..].iter().all(|&b| b == 0)));
    // No more sound arrives at all.
    let after = pty.read_for(2500);
    assert!(!lit(frames(&after).last().unwrap()));
}

/// A white picture with black bars of this height above and below.
fn film(e: &Engine, bar: usize) {
    let data: Vec<u8> = (0..320 * 180).flat_map(|i| [if (bar..180 - bar).contains(&(i / 320)) { 255 } else { 0 }; 4]).collect();
    e.push_frame(&Frame { data: &data, width: 320, height: 180, stride: 1280 });
}

#[test]
fn a_new_picture_shows_at_once_after_a_long_still() {
    let (pty, e) = (Pty::new(), engine(PLAIN));
    e.set_port(Some(pty.path.clone()));
    e.set_mode(Mode::Screen);
    film(&e, 90);
    let still = pty.read_for(2500);
    assert!((2..=5).contains(&frames(&still).len()), "{} sends for a still picture", frames(&still).len());
    let mut slowest = Duration::ZERO;
    for i in 0..5 {
        pty.read_for(200);
        let t = Instant::now();
        film(&e, if i % 2 == 0 { 0 } else { 90 });
        while e.leds()[40] == if i % 2 == 0 { [0; 3] } else { [85; 3] } {
            assert!(t.elapsed() < Duration::from_secs(1));
            std::thread::sleep(Duration::from_millis(1));
        }
        slowest = slowest.max(t.elapsed());
    }
    assert!(slowest < Duration::from_millis(25), "{slowest:?}");
}

#[test]
fn bars_are_found_in_a_paused_film_and_the_last_picture_wins() {
    let e = engine(PLAIN);
    e.set_mode(Mode::Screen);
    // Faster than bars are looked for, then no more pictures at all.
    for bar in [0, 0, 0, 0, 30] {
        film(&e, bar);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(e.leds()[40], [0; 3], "top light over the bar");
    std::thread::sleep(Duration::from_millis(4000));
    assert_eq!(e.leds()[40], [85; 3], "top light inside the film");
    // Another size starts over.
    let data = vec![255; 640 * 360 * 4];
    e.push_frame(&Frame { data: &data, width: 640, height: 360, stride: 2560 });
    std::thread::sleep(Duration::from_millis(100));
    assert!(e.leds()[..114].iter().all(|c| *c == [85; 3]));
}
