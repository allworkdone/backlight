//! Measures the engine: cargo run --release --example bench
//! Uses a pseudo-terminal in place of the controller, so no strip is needed.
use backlight_engine::{config::*, engine::*, layout::resolve, music::Listener, sample::*};
use std::ffi::CStr;
use std::hint::black_box;
use std::time::{Duration, Instant};

const W: usize = 320;
const H: usize = 180;

fn picture(shade: usize) -> Vec<u8> {
    (0..W * H * 4).map(|i| ((i / 4 % W + i / 4 / W + shade) % 200 + 50) as u8).collect()
}
fn frame(data: &[u8]) -> Frame<'_> {
    Frame { data, width: W, height: H, stride: W * 4 }
}
fn cpu() -> Duration {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let t = |v: libc::timeval| Duration::new(v.tv_sec as u64, v.tv_usec as u32 * 1000);
    t(u.ru_utime) + t(u.ru_stime)
}
fn each(name: &str, runs: u32, mut f: impl FnMut(u32)) {
    let t = Instant::now();
    (0..runs).for_each(&mut f);
    println!("{name:<34}{:>9.2} µs", t.elapsed().as_secs_f64() * 1e6 / runs as f64);
}

fn main() {
    let (a, b) = (picture(0), picture(90));
    let leds = resolve(&Layout::default());
    let area = Area { x: 0, y: 0, w: W, h: H };
    let mut out = vec![];
    for m in [Mapping::Mean, Mapping::Squared, Mapping::Dominant] {
        each(&format!("average a picture, {m:?}"), 2000, |_| sample(&frame(black_box(&a)), area, None, &leds, m, &mut out));
    }
    let sound: Vec<f32> = (0..960).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    let mut l = Listener::new(&Music::default());
    each("analyse music", 2000, |i| {
        black_box(l.render(i as u64 * 20, &sound, &leds));
    });

    let (master, path) = unsafe {
        let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(m >= 0 && libc::grantpt(m) == 0 && libc::unlockpt(m) == 0);
        (m, CStr::from_ptr(libc::ptsname(m)).to_str().unwrap().to_owned())
    };
    let count = std::sync::Arc::new(std::sync::Mutex::new((0usize, Instant::now())));
    let seen = count.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { libc::read(master, buf.as_mut_ptr().cast(), buf.len()) };
            if n > 0 {
                *seen.lock().unwrap() = (n as usize, Instant::now());
            }
        }
    });
    let run = |name: &str, mode: Mode, config: &str, every: Option<u64>, push: &dyn Fn(&Engine, u64)| {
        let e = Engine::new();
        let mut c = Config::parse(config).unwrap();
        c.device.speed = 0;
        e.set_config(c);
        e.set_port(Some(path.clone()));
        e.set_mode(mode);
        push(&e, 0);
        std::thread::sleep(Duration::from_millis(600));
        let (start, before) = (Instant::now(), cpu());
        for i in 1.. {
            if start.elapsed() > Duration::from_secs(4) {
                break;
            }
            match every {
                Some(ms) => {
                    push(&e, i);
                    std::thread::sleep(Duration::from_millis(ms));
                }
                None => std::thread::sleep(Duration::from_secs(4)),
            }
        }
        let used = cpu() - before;
        println!("{name:<34}{:>9.3} % of a core", used.as_secs_f64() * 100.0 / start.elapsed().as_secs_f64());
    };
    let picture = |e: &Engine, i: u64| e.push_frame(&frame(if i.is_multiple_of(2) { &a } else { &b }));
    run("lights off", Mode::Off, "{}", None, &|_, _| ());
    run("one colour", Mode::Color([255, 0, 0]), "{}", None, &|_, _| ());
    run("still screen", Mode::Screen, "{}", None, &picture);
    run("moving screen", Mode::Screen, "{}", Some(40), &picture);
    run("music", Mode::Music, "{}", Some(20), &|e, _| e.push_audio(&sound));

    // From handing over a picture to the first byte on the wire, without smoothing.
    let e = Engine::new();
    let mut c = Config::parse(r#"{"smoothing":{"enabled":false}}"#).unwrap();
    c.device.speed = 0;
    e.set_config(c);
    e.set_port(Some(path.clone()));
    e.set_mode(Mode::Screen);
    picture(&e, 0);
    std::thread::sleep(Duration::from_millis(500));
    let mut waits: Vec<f64> = (1..60)
        .filter_map(|i| {
            std::thread::sleep(Duration::from_millis(53 + i % 7));
            let sent = Instant::now();
            picture(&e, i);
            let limit = sent + Duration::from_millis(200);
            while Instant::now() < limit {
                let at = count.lock().unwrap().1;
                if at > sent {
                    return Some((at - sent).as_secs_f64() * 1000.0);
                }
                std::thread::sleep(Duration::from_micros(100));
            }
            None
        })
        .collect();
    waits.sort_by(f64::total_cmp);
    println!("picture to strip, typical {:>17.2} ms, worst {:.2} ms", waits[waits.len() / 2], waits[waits.len() - 1]);
}
