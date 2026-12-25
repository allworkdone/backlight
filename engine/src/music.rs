//! Lights that follow the sound playing on the Mac.
use crate::config::{Music, MusicStyle, Rect, Rgb};
use crate::effects::{hsv, scale};
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};

/// Samples per second the app delivers, one channel.
pub const RATE: usize = 48_000;
/// Samples looked at together: 43 ms, enough to tell bass notes apart.
pub const WINDOW: usize = 2048;
const BANDS: usize = 16;
const LOWEST: f64 = 40.0;
/// Songs have next to nothing above this, which would leave the top dark.
const HIGHEST: f64 = 10_000.0;
/// Bands up to about 180 Hz carry the beat.
const BASS: usize = 4;
/// Anything quieter counts as silence, so noise is never turned up.
const FLOOR: f64 = 0.0001;
/// Without new sound for this long, the last sound is over.
const STALE_MS: u64 = 200;

/// Loudness from 0 to 1 against the loudest recent sound, so volume does not matter.
#[derive(Clone, Copy, Default)]
struct Meter {
    peak: f64,
    level: f64,
}
impl Meter {
    /// Rises at once and falls over `fall` seconds.
    fn update(&mut self, value: f64, least: f64, fall: f64, dt: f64) {
        self.peak = (self.peak * (-dt / 8.0).exp()).max(value);
        let now = if value < FLOOR { 0.0 } else { (value / self.peak.max(least)).min(1.0) };
        self.level = now.max(self.level * (-dt / fall).exp());
        if self.level < 0.01 {
            self.level = 0.0;
        }
    }
}

pub struct Listener {
    cfg: Music,
    samples: VecDeque<f32>,
    heard_ms: u64,
    last_ms: Option<u64>,
    bands: [Meter; BANDS],
    overall: Meter,
    beat: Meter,
    bass_average: f64,
    time: f64,
}

impl Listener {
    pub fn new(cfg: &Music) -> Self {
        Self {
            cfg: cfg.clone(),
            samples: VecDeque::from(vec![0.0; WINDOW]),
            heard_ms: 0,
            last_ms: None,
            bands: Default::default(),
            overall: Meter::default(),
            beat: Meter::default(),
            bass_average: 0.0,
            time: 0.0,
        }
    }

    pub fn set(&mut self, cfg: &Music) {
        self.cfg = cfg.clone();
    }

    /// `sound` is what arrived since the last call.
    pub fn render(&mut self, now_ms: u64, sound: &[f32], layout: &[Option<Rect>]) -> Vec<Rgb> {
        let dt = self.last_ms.map_or(0.0, |l| now_ms.saturating_sub(l) as f64 / 1000.0).min(1.0);
        self.last_ms = Some(now_ms);
        self.time += dt;
        if !sound.is_empty() {
            self.heard_ms = now_ms;
            self.samples.extend(sound.iter().map(|s| if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 }));
            self.samples.drain(..self.samples.len() - WINDOW);
        } else if now_ms.saturating_sub(self.heard_ms) > STALE_MS {
            self.samples.iter_mut().for_each(|s| *s = 0.0);
        }
        self.measure(dt);
        layout.iter().map(|l| l.map_or([0; 3], |r| self.light(height(&r)))).collect()
    }

    fn measure(&mut self, dt: f64) {
        let loudness = spectrum(self.samples.make_contiguous());
        let loudest = self.bands.iter().map(|b| b.peak).chain(loudness).fold(0.0, f64::max);
        for (b, &v) in self.bands.iter_mut().zip(&loudness) {
            // Treble is far quieter than bass in most music, so each band is measured
            // against itself, unless it is so faint that it is only spill.
            b.update(v, loudest * 0.015, 0.25, dt);
        }
        let total = loudness.iter().map(|v| v * v).sum::<f64>().sqrt();
        self.overall.update(total, FLOOR, 0.35, dt);

        // A beat is bass above its own recent average; a steady hum is not one.
        let bass = loudness[..BASS].iter().map(|v| v * v).sum::<f64>().sqrt();
        self.beat.update((bass - self.bass_average).max(0.0), FLOOR, 0.3, dt);
        self.bass_average += (bass - self.bass_average) * (1.0 - (-dt / 0.8).exp());
    }

    /// `at` runs from 0 at the bottom centre, up both sides, to 1 at the top centre.
    fn light(&self, at: f64) -> Rgb {
        let boost = |v: f64| (v * self.cfg.sensitivity as f64).min(1.0);
        let color = |hue: f64| self.cfg.color.unwrap_or_else(|| hsv(hue, 1.0, 1.0));
        match self.cfg.style {
            MusicStyle::Spectrum => {
                let p = at * (BANDS - 1) as f64;
                let (i, k) = ((p as usize).min(BANDS - 2), p - (p as usize).min(BANDS - 2) as f64);
                let v = self.bands[i].level * (1.0 - k) + self.bands[i + 1].level * k;
                // Evens out the display gamma, which dims middle levels.
                scale(color(at * 0.8), boost(v).powf(0.6))
            }
            MusicStyle::Pulse => {
                // The sound itself keeps a glow between beats.
                let v = boost(self.beat.level).max(0.35 * boost(self.overall.level));
                scale(color(self.time / 24.0), v)
            }
            MusicStyle::Level => {
                // Green at the bottom, red at the top, with a soft edge.
                scale(color((1.0 - at) / 3.0), (boost(self.overall.level) * 1.05 - at) / 0.05)
            }
        }
    }
}

fn height(r: &Rect) -> f64 {
    let x = ((r.hmin + r.hmax) as f64 / 2.0 - 0.5).abs() * 16.0 / 9.0;
    let y = (r.vmin + r.vmax) as f64 / 2.0 - 0.5;
    x.atan2(y) / PI
}

/// Loudness of each band, from low to high.
fn spectrum(samples: &[f32]) -> [f64; BANDS] {
    let n = samples.len();
    let mut v: Vec<(f64, f64)> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| (s as f64 * (0.5 - 0.5 * (TAU * i as f64 / n as f64).cos()), 0.0))
        .collect();
    fft(&mut v);
    let bin = |hz: f64| (hz * n as f64 / RATE as f64).round() as usize;
    let edge = |b: usize| bin(LOWEST * (HIGHEST / LOWEST).powf(b as f64 / BANDS as f64));
    std::array::from_fn(|b| {
        let power: f64 = v[edge(b)..edge(b + 1).max(edge(b) + 1)].iter().map(|(r, i)| r * r + i * i).sum();
        power.sqrt() * 4.0 / n as f64
    })
}

/// In-place Fourier transform. The length must be a power of two.
fn fft(v: &mut [(f64, f64)]) {
    let n = v.len();
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            v.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (sin, cos) = (-PI * k as f64 / half as f64).sin_cos();
            for a in (k..n).step_by(half * 2) {
                let (x, y) = (v[a], v[a + half]);
                let t = (y.0 * cos - y.1 * sin, y.0 * sin + y.1 * cos);
                v[a] = (x.0 + t.0, x.1 + t.1);
                v[a + half] = (x.0 - t.0, x.1 - t.1);
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Layout, layout::resolve};

    const STEP: u64 = 20;

    struct Room {
        listener: Listener,
        layout: Vec<Option<Rect>>,
        now: u64,
    }
    impl Room {
        fn new(style: MusicStyle) -> Self {
            let listener = Listener::new(&Music { style, ..Music::default() });
            Self { listener, layout: resolve(&Layout::default()), now: 0 }
        }
        /// Plays `sound(seconds)` and returns every picture.
        fn play(&mut self, ms: u64, sound: impl Fn(f64) -> f64) -> Vec<Vec<Rgb>> {
            (0..ms / STEP)
                .map(|_| {
                    let start = self.now as usize * RATE / 1000;
                    let s: Vec<f32> =
                        (start..start + 960).map(|i| sound(i as f64 / RATE as f64) as f32).collect();
                    self.now += STEP;
                    self.listener.render(self.now, &s, &self.layout)
                })
                .collect()
        }
        fn quiet(&mut self, ms: u64) -> Vec<Rgb> {
            self.now += STEP;
            (0..ms / STEP).fold(vec![], |_, _| {
                self.now += STEP;
                self.listener.render(self.now, &[], &self.layout)
            })
        }
        /// Mean brightness of the lights along the bottom and top edges.
        fn edges(&self, leds: &[Rgb]) -> (f64, f64) {
            let mean = |keep: &dyn Fn(f64) -> bool| {
                let v: Vec<f64> = (leds.iter().zip(&self.layout))
                    .filter(|(_, l)| l.is_some_and(|r| keep(height(&r))))
                    .map(|(c, _)| *c.iter().max().unwrap() as f64)
                    .collect();
                v.iter().sum::<f64>() / v.len() as f64
            };
            (mean(&|h| h < 0.2), mean(&|h| h > 0.8))
        }
    }
    fn tone(hz: f64, gain: f64) -> impl Fn(f64) -> f64 {
        move |t| gain * (TAU * hz * t).sin()
    }
    fn dark(leds: &[Rgb]) -> bool {
        leds.iter().all(|c| *c == [0; 3])
    }

    #[test]
    fn fft_finds_a_tone_at_its_loudness() {
        let s: Vec<f32> = (0..WINDOW).map(|i| tone(1000.0, 0.5)(i as f64 / RATE as f64) as f32).collect();
        let v = spectrum(&s);
        let top = (0..BANDS).max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap();
        let hz = |b: usize| LOWEST * (HIGHEST / LOWEST).powf(b as f64 / BANDS as f64);
        assert!(hz(top) < 1000.0 && hz(top + 1) > 1000.0, "{v:?}");
        assert!((0.4..0.8).contains(&v[top]), "{v:?}");
    }

    #[test]
    fn bass_lights_the_bottom_and_treble_the_top() {
        let mut r = Room::new(MusicStyle::Spectrum);
        let shown = r.play(1000, tone(60.0, 0.5)).pop().unwrap();
        let (bottom, top) = r.edges(&shown);
        assert!(bottom > 60.0 && top < 20.0, "{bottom} {top}");
        let mut r = Room::new(MusicStyle::Spectrum);
        let shown = r.play(1000, tone(8_500.0, 0.5)).pop().unwrap();
        let (bottom, top) = r.edges(&shown);
        assert!(top > 60.0 && bottom < 20.0, "{bottom} {top}");
    }

    #[test]
    fn silence_goes_dark_with_or_without_samples() {
        for style in [MusicStyle::Spectrum, MusicStyle::Pulse, MusicStyle::Level] {
            let mut r = Room::new(style);
            assert!(dark(&r.quiet(100)));
            assert!(!dark(r.play(300, tone(80.0, 0.5)).last().unwrap()), "{style:?}");
            assert!(dark(&r.quiet(2000)), "{style:?} stays lit");
            r.play(300, tone(80.0, 0.5));
            assert!(dark(r.play(2000, |_| 0.0).last().unwrap()), "{style:?} stays lit");
            assert!(dark(r.play(300, tone(80.0, 0.00005)).last().unwrap()), "{style:?} shows noise");
        }
    }

    #[test]
    fn volume_does_not_matter() {
        for style in [MusicStyle::Spectrum, MusicStyle::Level] {
            let show = |gain: f64| Room::new(style).play(1000, move |t| gain * mix(t)).pop().unwrap();
            let near = show(0.8).iter().flatten().zip(show(0.2).iter().flatten()).all(|(a, b)| a.abs_diff(*b) < 12);
            assert!(near, "{style:?}");
        }
    }

    /// Loud bass, quieter middle, faint treble: the balance of a real song.
    fn mix(t: f64) -> f64 {
        tone(60.0, 0.6)(t) + tone(900.0, 0.12)(t) + tone(6_000.0, 0.03)(t) + tone(8_500.0, 0.03)(t)
    }

    #[test]
    fn faint_treble_still_lights_the_top() {
        let mut r = Room::new(MusicStyle::Spectrum);
        let shown = r.play(1000, mix).pop().unwrap();
        let (bottom, top) = r.edges(&shown);
        assert!(bottom > 60.0 && top > 60.0, "{bottom} {top}");
    }

    #[test]
    fn pulse_follows_the_beat() {
        let mut r = Room::new(MusicStyle::Pulse);
        // A drum twice a second over a steady high tone.
        let shown = r.play(4000, |t| {
            let since = t % 0.5;
            0.6 * (-since * 18.0).exp() * (TAU * 70.0 * since).sin() + 0.05 * (TAU * 2000.0 * t).sin()
        });
        let v: Vec<u8> = shown[100..].iter().map(|l| *l[0].iter().max().unwrap()).collect();
        let peaks = v.windows(2).filter(|w| w[1] > w[0].saturating_add(60)).count();
        assert!((3..=8).contains(&peaks), "{peaks} beats in 2 seconds: {v:?}");
        assert!(*v.iter().max().unwrap() > 200 && *v.iter().min().unwrap() < 130, "{v:?}");
    }

    #[test]
    fn bad_samples_are_harmless() {
        let mut r = Room::new(MusicStyle::Spectrum);
        r.play(100, |_| f64::NAN);
        r.play(100, |_| f64::INFINITY);
        assert!(!dark(r.play(400, tone(60.0, 0.5)).last().unwrap()));
        assert!(r.listener.render(9999, &[0.5], &[]).is_empty());
    }
}
