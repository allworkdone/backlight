//! Drives the engine through two joined serial ports, named in BACKLIGHT_PORTS as "COM8,COM9".
#![cfg(windows)]
use backlight_engine::{config::Config, engine::*};
use std::time::{Duration, Instant};

fn wait(e: &Engine, s: Status) {
    let end = Instant::now() + Duration::from_secs(10);
    while e.status() != s {
        assert!(Instant::now() < end, "still {:?}, wanted {s:?}", e.status());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore]
fn colours_arrive_on_a_real_port() {
    let ports = std::env::var("BACKLIGHT_PORTS").expect("BACKLIGHT_PORTS");
    let (ours, theirs) = ports.split_once(',').unwrap();
    let open = |p: &str| serialport::new(p, 1_000_000).timeout(Duration::from_millis(50)).open();
    let mut far = open(theirs).unwrap();
    let blocker = open(ours).unwrap();

    let e = Engine::new();
    e.set_config(Config::default());
    e.set_mode(Mode::Color([255, 0, 0]));
    e.set_port(Some(ours.into()));
    wait(&e, Status::Busy);
    drop(blocker);
    wait(&e, Status::Connected);

    let (mut got, mut b) = (vec![], [0u8; 4096]);
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let n = far.read(&mut b).unwrap_or(0);
        got.extend_from_slice(&b[..n]);
    }
    println!("{} bytes", got.len());
    assert_eq!(got.len() % 456, 0, "whole frames only");
    let frames: Vec<_> = got.chunks(456).collect();
    assert!(frames.len() >= 2 && frames.iter().all(|f| f[..6] == [0x41, 0x64, 0x61, 0, 0x95, 0xC0]));
    let last = frames.last().unwrap();
    assert_eq!((&last[6..9], &last[453..]), (&[255, 0, 0][..], &[0, 0, 0][..]));

    // The strip goes dark at the end.
    e.stop();
    let mut got = vec![];
    while let Ok(n) = far.read(&mut b) {
        got.extend_from_slice(&b[..n]);
    }
    assert!(got.len() >= 456 && got[got.len() - 450..].iter().all(|&v| v == 0));
}
