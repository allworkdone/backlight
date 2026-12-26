//! Animations that need no picture. Ported from Hyperion 2.0.16's effect scripts,
//! except Fire, Matrix and Lights, which replace its animated images.
use crate::config::{Effect, EffectKind, Rect, Rgb};
use EffectKind::*;
use std::f64::consts::TAU;

const BLACK: Rgb = [0; 3];

pub(crate) fn hsv(h: f64, s: f64, v: f64) -> Rgb {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = h.fract();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let c = match h as u8 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    c.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8)
}
fn hue_of(c: Rgb) -> f64 {
    let [r, g, b] = c.map(|v| v as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        (g - b) / d
    } else if max == g {
        2.0 + (b - r) / d
    } else {
        4.0 + (r - g) / d
    };
    (h / 6.0).rem_euclid(1.0)
}
pub(crate) fn scale(c: Rgb, k: f64) -> Rgb {
    c.map(|v| (v as f64 * k.clamp(0.0, 1.0)) as u8)
}
fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    std::array::from_fn(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * k.clamp(0.0, 1.0)).round() as u8)
}

/// Small random generator; the effects need variety, not quality.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

/// Gradient colours with opacity at positions 0 to 255.
type Stops = Vec<(f64, Rgb, f64)>;

fn gradient(stops: &Stops, pos: f64) -> (Rgb, f64) {
    let after = stops.iter().position(|s| s.0 >= pos).unwrap_or(stops.len());
    if after == 0 || after == stops.len() {
        let s = stops[after.min(stops.len() - 1)];
        return (s.1, s.2);
    }
    let (a, b) = (stops[after - 1], stops[after]);
    let k = (pos - a.0) / (b.0 - a.0).max(1e-9);
    let alpha = a.2 + (b.2 - a.2) * k;
    // Fading to transparent keeps the visible colour.
    let color = if a.2 == 0.0 { b.1 } else if b.2 == 0.0 { a.1 } else { mix(a.1, b.1, k) };
    (color, alpha)
}
fn wheel(colors: &[(Rgb, f64)]) -> Stops {
    let step = (255 / colors.len()) as f64;
    let last = colors[colors.len() - 1];
    let mut s = vec![(0.0, last.0, last.1)];
    s.extend(colors.iter().enumerate().map(|(i, c)| ((i + 1) as f64 * step, c.0, c.1)));
    s
}

/// Where a light is on a 16:9 picture.
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}
impl Point {
    /// Anticlockwise degrees from the right, around (cx, cy).
    fn angle(self, cx: f64, cy: f64) -> f64 {
        (cy - self.y).atan2((self.x - cx) * 16.0 / 9.0).to_degrees()
    }
}

struct Trail {
    x: usize,
    head: f64,
    speed: f64,
    len: usize,
    hue: f64,
}

pub struct Player {
    cfg: Effect,
    /// Seconds played, with speed applied.
    time: f64,
    last_ms: Option<u64>,
    random: Rng,
    /// Steps done by effects that move in steps.
    steps: u64,
    leds: Vec<Rgb>,
    from: Vec<Rgb>,
    trails: Vec<Trail>,
    start_hue: f64,
    column: (i32, i32),
    levels: [f64; 25],
    collision: Option<Crash>,
    pac: (u64, usize),
}

struct Crash {
    pos: [i64; 2],
    hue: [f64; 2],
    shift: usize,
    burst: Option<(i64, i64)>,
}

const GRID: (usize, usize) = (32, 18);

impl Player {
    pub fn new(cfg: &Effect) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut random = Rng(seed | 1);
        random.next();
        let start_hue = random.next();
        Self {
            cfg: cfg.clone(),
            time: 0.0,
            last_ms: None,
            random,
            steps: 0,
            leds: vec![],
            from: vec![],
            trails: vec![],
            start_hue,
            column: (0, 1),
            levels: [0.0; 25],
            collision: None,
            pac: (0, 10),
        }
    }

    /// Changes speed or colour without starting over; another effect starts fresh.
    pub fn set(&mut self, cfg: &Effect) {
        if cfg.kind == self.cfg.kind {
            self.cfg = cfg.clone();
        } else {
            *self = Self::new(cfg);
        }
    }

    /// Playback was interrupted: carry on from here instead of catching up.
    pub fn pause(&mut self) {
        self.last_ms = None;
    }

    pub fn render(&mut self, now_ms: u64, layout: &[Option<Rect>]) -> Vec<Rgb> {
        let n = layout.len();
        if n == 0 {
            return vec![];
        }
        let dt = self.last_ms.map_or(0.0, |l| now_ms.saturating_sub(l) as f64 / 1000.0).min(1.0);
        self.last_ms = Some(now_ms);
        self.time += dt * self.cfg.speed as f64;
        if self.leds.len() != n {
            self.leds = vec![BLACK; n];
            self.from = vec![BLACK; n];
            self.collision = None;
        }
        let points: Vec<Point> = layout
            .iter()
            .map(|r| {
                r.map_or(Point { x: 0.5, y: 0.5 }, |r| Point {
                    x: (r.hmin + r.hmax) as f64 / 2.0,
                    y: (r.vmin + r.vmax) as f64 / 2.0,
                })
            })
            .collect();
        self.draw(n, &points)
    }

    fn color(&self, default: Rgb) -> Rgb {
        self.cfg.color.unwrap_or(default)
    }

    /// Runs `f` once for every `every` seconds that passed.
    fn step(&mut self, every: f64, mut f: impl FnMut(&mut Self)) {
        let due = (self.time / every) as u64 + 1;
        // After a long gap a few steps are enough to look right.
        self.steps = self.steps.max(due.saturating_sub(400));
        while self.steps < due {
            self.steps += 1;
            f(self);
        }
    }

    fn draw(&mut self, n: usize, points: &[Point]) -> Vec<Rgb> {
        let t = self.time;
        let all = |c: Rgb| vec![c; n];
        // Colour of each light from its place along the strip, moving forward by `shift` lights.
        let ring = |shift: f64, f: &dyn Fn(usize) -> Rgb| -> Vec<Rgb> {
            (0..n).map(|i| f((i as i64 - shift as i64).rem_euclid(n as i64) as usize)).collect()
        };
        let each = |f: &dyn Fn(Point) -> Rgb| -> Vec<Rgb> { points.iter().map(|&p| f(p)).collect() };

        match self.cfg.kind {
            // Colour wheels
            RainbowSwirl | RainbowSwirlFast => {
                let s: Stops = [
                    (0., [255, 0, 0]), (25., [255, 230, 0]), (63., [255, 255, 0]), (100., [0, 255, 0]),
                    (127., [0, 255, 200]), (159., [0, 255, 255]), (191., [0, 0, 255]), (224., [255, 0, 255]),
                    (255., [255, 0, 127]),
                ]
                .map(|(p, c)| (p, c, 1.0))
                .into();
                let time = if self.cfg.kind == RainbowSwirl { 20.0 } else { 7.0 };
                each(&|p| swirl(&s, p, t / time).0)
            }
            AtomicSwirl => {
                let c = (self.color([255, 255, 0]), 1.0);
                let k = (BLACK, 1.0);
                let s = wheel(&[k, k, c, k, k, c, k, k, c]);
                each(&|p| swirl(&s, p, t / 25.0).0)
            }
            DoubleSwirl => {
                let base = wheel(&[([255, 0, 0], 1.0), ([20, 0, 255], 1.0)]);
                let (clear, dark) = ((BLACK, 0.0), (BLACK, 1.0));
                let top = wheel(&[clear, clear, clear, dark, clear, clear, clear, dark]);
                each(&|p| {
                    let (c, (_, shade)) = (swirl(&base, p, t / 25.0).0, swirl(&top, p, -t / 25.0));
                    scale(c, 1.0 - shade)
                })
            }
            RainbowMood => all(hsv(t / 60.0, 1.0, 1.0)),
            Waves | SeaWaves => {
                let (colors, cx, cy, time): (&[Rgb], f64, f64, f64) = if self.cfg.kind == Waves {
                    (&[[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]], -0.15, -0.25, 90.0)
                } else {
                    (&[[8, 0, 255], [0, 161, 255], [0, 222, 255], [0, 153, 255], [38, 0, 255], [0, 199, 255]], 1.25, -0.25, 60.0)
                };
                let k = colors.len();
                let far = 1.3 * (cx.max(1.0 - cx) * 16.0 / 9.0).hypot(cy.max(1.0 - cy));
                each(&|p| {
                    let d = ((p.x - cx) * 16.0 / 9.0).hypot(p.y - cy) / far;
                    let at = (d - t / time).rem_euclid(1.0) * k as f64;
                    mix(colors[at as usize % k], colors[(at as usize + 1) % k], at.fract())
                })
            }
            Plasma => each(&|p| {
                let (x, y) = (p.x * 64.0, p.y * 64.0);
                let v = 512.0
                    + 128.0 * ((x / 16.0).sin() + (y / 8.0).sin() + (x + y).sin() / 16.0 + (x.hypot(y) / 8.0).sin());
                hsv((v / 4.0 + t * 25.0) / 255.0, 1.0, 1.0)
            }),

            Juggler => {
                // Eight dots swing around the screen, each leaving a tail that fades within a second.
                const TAIL: usize = 30;
                let dots: Vec<(f64, f64, Rgb)> = (0..8 * TAIL)
                    .map(|k| {
                        let (i, back) = ((k / TAIL) as f64, (k % TAIL) as f64 / 30.0);
                        let turn = (t - back).max(0.0) / 60.0 * TAU;
                        let x = ((turn * (i + 5.0) + i * 1.3).sin() + 1.0) / 2.0;
                        let y = ((turn * (i + 3.0) + i * 0.9 + TAU / 2.0).sin() + 1.0) / 2.0;
                        (x, y, scale(hsv(i * 32.0 / 255.0, 200.0 / 255.0, 1.0), 0.9f64.powf(back * 60.0)))
                    })
                    .collect();
                each(&|p| {
                    let mut c = BLACK;
                    for &(x, y, dot) in &dots {
                        let near = 1.0 - ((p.x - x) * 16.0 / 9.0).hypot(p.y - y) / 0.15;
                        if near > 0.0 {
                            let d = scale(dot, near.sqrt());
                            (0..3).for_each(|i| c[i] = c[i].max(d[i]));
                        }
                    }
                    c
                })
            }

            // Moods
            BlueBlobs => self.blobs(n, [0, 0, 255], 60.0, None),
            GreenBlobs => self.blobs(n, [0, 255, 0], 60.0, None),
            RedBlobs => self.blobs(n, [255, 0, 0], 60.0, None),
            ColdBlobs => self.blobs(n, [0, 0, 255], 30.0, Some((160.0, 320.0, 2.0))),
            WarmBlobs => self.blobs(n, [255, 0, 0], 30.0, Some((-27.0, 151.0, 2.0))),
            FullColorBlobs => {
                let c = hsv(self.start_hue + t / 0.2 / 360.0, 1.0, 1.0);
                self.blobs(n, c, 30.0, None)
            }
            Candle => {
                let hue = hue_of(self.color([255, 138, 0]));
                self.step(0.2, |s| {
                    for i in 0..n {
                        let h = hue + (s.random.next() - 0.5) * 0.02;
                        s.leds[i] = hsv(h, 1.0, (4 + s.random.below(12)) as f64 / 15.0);
                    }
                });
                self.leds.clone()
            }
            Fire => each(&|p| {
                let flicker = noise(p.x * 9.0, p.y * 5.0 + t * 2.5) * 0.6 + noise(p.x * 21.0, p.y * 11.0 + t * 6.0) * 0.4;
                let heat = (p.y * 0.75 + flicker * 0.9 - 0.25).clamp(0.0, 1.0);
                [(heat * 2.2).min(1.0), ((heat - 0.3) * 1.1).clamp(0.0, 0.7), ((heat - 0.9) * 1.5).max(0.0)]
                    .map(|v| (v * 255.0) as u8)
            }),
            Lights => {
                const BULBS: [Rgb; 5] = [[255, 40, 20], [255, 180, 0], [30, 220, 60], [40, 90, 255], [230, 40, 220]];
                (0..n)
                    .map(|i| {
                        let bulb = i / 3;
                        let pulse = (t * 1.6 + bulb as f64 * 2.4).sin() * 0.5 + 0.5;
                        scale(BULBS[bulb % 5], 0.1 + 0.9 * pulse * pulse)
                    })
                    .collect()
            }
            Random => {
                const EVERY: f64 = 0.75;
                self.step(EVERY, |s| {
                    s.from.clone_from(&s.leds);
                    for i in 0..n {
                        if s.random.below(10) == 1 {
                            s.leds[i] = hsv(s.random.next(), 1.0, s.random.next());
                        }
                    }
                });
                let k = (t / EVERY).fract();
                self.from.iter().zip(&self.leds).map(|(a, b)| mix(*a, *b, k)).collect()
            }

            // Fades. Breath and strobes repeat; the cinema effects play once and stay.
            Breath => {
                let c = self.color([255; 3]);
                all(fade(scale(c, 0.2), c, [3.0, 0.05, 1.0, 0.25], t))
            }
            CinemaBrighten => all(mix([136, 97, 7], [238, 173, 47], t / 5.0)),
            CinemaDim => all(mix([238, 173, 47], [136, 97, 7], t / 5.0)),
            NotifyBlue => {
                let round = t.rem_euclid(3.0 * 0.49 + 2.0);
                all(if round < 3.0 * 0.49 { fade([0, 0, 50], [0, 0, 255], [0.2, 0.04, 0.1, 0.15], round) } else { BLACK })
            }
            StrobeRed => all(fade(self.color([255, 0, 0]), BLACK, [0.1, 0.1, 0.1, 0.1], t)),
            StrobeWhite => all(fade([255; 3], BLACK, [0.0, 0.05, 0.1, 0.01], t)),

            // Moving along the strip
            KnightRider => {
                let c = self.color([255, 0, 0]);
                self.step(1.0 / 25.0, |s| {
                    let (mut at, mut dir) = s.column;
                    if at + dir < 0 || at + dir > 24 {
                        dir = -dir;
                    }
                    at += dir;
                    s.column = (at, dir);
                    s.levels.iter_mut().for_each(|l| *l *= 0.7);
                    s.levels[at as usize] = 1.0;
                });
                each(&|p| scale(c, self.levels[((p.x * 25.0) as usize).min(24)]))
            }
            PoliceSolid | PoliceSingle => {
                let half = n / 2;
                let (count, time) = if self.cfg.kind == PoliceSolid { (half, 1.0) } else { (half.min(10), 1.5) };
                ring(t / time * n as f64, &|j| {
                    if j < count.max(1) {
                        [255, 0, 0]
                    } else if j >= half && j < half + count {
                        [0, 0, 255]
                    } else {
                        BLACK
                    }
                })
            }
            Snake => {
                let len = (n / 10).max(1);
                let c = self.color([255, 0, 0]);
                ring(-t / 12.0 * n as f64, &|j| if j < len { scale(c, 1.0 - j as f64 / len as f64) } else { BLACK })
            }
            XMas => {
                let odd = (t / 0.75) as usize % 2;
                (0..n).map(|i| if (i + odd).is_multiple_of(2) { [255; 3] } else { [255, 0, 0] }).collect()
            }
            Sparks => {
                let c = self.color([255; 3]);
                self.step(0.05, |s| {
                    for i in 0..n {
                        s.leds[i] = if s.random.next() < 0.005 { c } else { BLACK };
                    }
                });
                self.leds.clone()
            }
            Traces => {
                // Six runners, each setting one colour channel as it passes.
                self.step(0.004, |s| {
                    for r in 0..6u64 {
                        let every = 10 - r;
                        if s.steps.is_multiple_of(every) {
                            let at = (s.steps / every) as usize % n;
                            let level = if r < 3 { 255.0 } else { 100.0 };
                            s.leds[at][r as usize % 3] = (level * (0.2 + 0.8 * s.random.next())) as u8;
                        }
                    }
                });
                self.leds.clone()
            }
            Trails => self.trails(points, 8, 0.03, 2..8, |_| None),
            TrailsColor => self.trails(points, 16, 0.05, 2..7, |r| Some(r.next())),
            Matrix => self.trails(points, 26, 0.05, 5..13, |_| Some(1.0 / 3.0)),
            Collision => {
                self.step(0.1, |s| s.collide(n));
                self.leds.clone()
            }
            PacMan => self.pacman(n),

            // Pictures and tests
            LightClock => {
                let (h, m, s) = local_time();
                let hand = |stops: [(f64, Rgb, f64); 4], degrees: f64, p: Point, under: Rgb| {
                    let pos = (p.angle(0.5, 0.5) - (90.0 - degrees)).rem_euclid(360.0) / 360.0 * 255.0;
                    let (c, a) = gradient(&stops.into(), pos);
                    mix(under, c, a)
                };
                let (hc, mc, sc) = ([0, 0, 255], [0, 255, 0], [255, 0, 0]);
                each(&|p| {
                    let c = hand([(0., hc, 1.), (90., hc, 1.), (150., hc, 0.5), (191., hc, 0.)], (h % 12.0) * 30.0, p, BLACK);
                    let c = hand([(0., mc, 1.), (35., mc, 1.), (50., mc, 0.5), (90., mc, 0.)], m * 6.0, p, c);
                    hand([(0., sc, 1.), (8., sc, 1.), (10., sc, 0.), (255., sc, 0.)], s * 6.0, p, c)
                })
            }
            Flags => each(&|p| {
                if ((t / 2.0) as u64).is_multiple_of(2) {
                    if p.y < 0.33 { BLACK } else if p.y < 0.66 { [255, 0, 0] } else { [255, 204, 0] }
                } else if (0.4..0.6).contains(&p.y) || (0.28..0.42).contains(&p.x) {
                    [254, 204, 0]
                } else {
                    [0, 106, 167]
                }
            }),
            Shutdown => {
                const STEP: f64 = 0.6;
                let alarm = self.color([255, 0, 0]);
                let k = (t % (16.0 * STEP + 3.0)) / STEP;
                if k < 6.0 {
                    all(if k as u64 % 2 == 1 { alarm } else { BLACK })
                } else if k < 16.0 + 1.0 / STEP {
                    let filled = ((k - 5.0).floor() / 10.0).min(1.0);
                    each(&|p| if p.y >= 1.0 - filled { alarm } else { BLACK })
                } else {
                    all([255, 174, 11])
                }
            }
            LedTest => all([[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3], BLACK][(t / 0.5) as usize % 5]),
            LedTestSequence => {
                let lit = (t / 0.5) as usize % (n + 1);
                (0..n).map(|i| if i <= lit && lit < n { [[255, 0, 0], [0, 255, 0], [0, 0, 255]][i % 3] } else { BLACK }).collect()
            }
        }
    }

    /// `drift` is lowest hue, highest hue and seconds per degree.
    fn blobs(&self, n: usize, color: Rgb, spread: f64, drift: Option<(f64, f64, f64)>) -> Vec<Rgb> {
        const BLOBS: f64 = 5.0;
        let t = self.time;
        let start = hue_of(color) * 360.0;
        let base = drift.map_or(start, |(low, high, rate)| {
            // Back and forth between the two, beginning at the start colour.
            let span = high - low;
            let at = (start - low + t / rate).rem_euclid(2.0 * span);
            low + if at > span { 2.0 * span - at } else { at }
        });
        let moved = t / 0.2;
        (0..n)
            .map(|i| {
                let along = TAU * (i as f64 - moved) / n as f64;
                let level = (TAU * BLOBS * i as f64 / n as f64 - BLOBS * TAU / 2.0 * t / 60.0).sin().max(0.0);
                hsv((base + spread * along.sin()) / 360.0, 1.0, level)
            })
            .collect()
    }

    /// Streaks falling down the screen. `hue` picks a colour, or `None` for the chosen one.
    fn trails(
        &mut self, points: &[Point], count: usize, every: f64, len: std::ops::Range<usize>,
        hue: impl Fn(&mut Rng) -> Option<f64>,
    ) -> Vec<Rgb> {
        let (w, h) = GRID;
        let plain = self.color([255; 3]);
        self.step(every, |s| {
            for t in &mut s.trails {
                t.head += t.speed;
            }
            s.trails.retain(|t| t.head - (t.len as f64) < h as f64);
            while s.trails.len() < count {
                let first = s.steps < 2;
                s.trails.push(Trail {
                    x: s.random.below(w),
                    head: if first { s.random.next() * h as f64 } else { 0.0 },
                    speed: 0.2 + 0.6 * s.random.next(),
                    len: len.start + s.random.below(len.len()),
                    hue: hue(&mut s.random).unwrap_or(-1.0),
                });
            }
        });
        points
            .iter()
            .map(|p| {
                let (x, y) = (((p.x * w as f64) as usize).min(w - 1), (p.y * h as f64).min(h as f64 - 0.5));
                let mut best = (0.0, BLACK);
                for t in self.trails.iter().filter(|t| t.x == x) {
                    let behind = t.head - y;
                    let level = 1.0 - behind / t.len as f64;
                    if behind >= 0.0 && level > best.0 {
                        best = (level, if t.hue < 0.0 { scale(plain, level) } else { hsv(t.hue, 1.0, level) });
                    }
                }
                best.1
            })
            .collect()
    }

    /// Two streaks race towards each other and burst where they meet.
    fn collide(&mut self, n: usize) {
        const TRAIL: i64 = 5;
        const RADIUS: i64 = 8;
        let size = n as i64;
        let mut c = self.collision.take().unwrap_or_else(|| Crash {
            pos: [0, size - 1],
            hue: [self.random.next(), self.random.next()],
            shift: self.random.below(n),
            burst: None,
        });
        let mut leds = vec![BLACK; n];
        let mut put = |at: i64, color: Rgb| {
            if (0..size).contains(&at) {
                leds[(at as usize + c.shift) % n] = color;
            }
        };
        if let Some((at, d)) = c.burst {
            for i in at - d..at + d {
                let hue = c.hue[self.random.below(2)];
                put(i, hsv(hue, 1.0, (RADIUS - d) as f64 / RADIUS as f64));
            }
            c.burst = Some((at, d + 1));
            self.leds = leds;
            self.collision = (d < RADIUS).then_some(c);
            return;
        }
        for (k, dir) in [(0, 1), (1, -1)] {
            for b in (0..TRAIL).rev() {
                put(c.pos[k] - dir * b, hsv(c.hue[k], 1.0, (TRAIL - b) as f64 / TRAIL as f64));
            }
        }
        c.pos = [c.pos[0] + 1, c.pos[1] - 1];
        if c.pos[0] >= c.pos[1] {
            c.burst = Some((c.pos[0], 1));
        }
        self.leds = leds;
        self.collision = Some(c);
    }

    fn pacman(&mut self, n: usize) -> Vec<Rgb> {
        const GHOSTS: [(usize, Rgb); 4] =
            [(13, [255, 184, 255]), (19, [0, 255, 255]), (25, [255, 184, 81]), (31, [255, 0, 0])];
        let step = (self.time / (4.0 / n as f64).max(0.02)) as u64;
        // One round: run away, reach the light, chase the ghosts back.
        let (mut start, mut light) = self.pac;
        light = light.min(n - 1);
        let length = |light: usize| (4 * n - 2 * light) as u64;
        while step - start >= length(light) {
            start += length(light);
            light = (10 + self.random.below(n)).min(n - 1);
        }
        self.pac = (start, light);
        let s = (step - start) as usize;
        let escaping = s < 2 * n - light;
        let turn = if escaping { s as i64 } else { (2 * n - light) as i64 - (s as i64 - (2 * n - light) as i64) };
        (0..n)
            .map(|i| {
                let j = (i as i64 + turn).rem_euclid(n as i64) as usize;
                if j == 1 {
                    [255, 255, 0]
                } else if let Some(g) = GHOSTS.iter().find(|g| g.0 == j) {
                    if escaping { g.1 } else { [33, 33, 255] }
                } else if escaping && s >= n && i == light {
                    [255, 184, 174]
                } else {
                    BLACK
                }
            })
            .collect()
    }
}

/// Colour around the middle of the screen after `turns` turns.
fn swirl(stops: &Stops, p: Point, turns: f64) -> (Rgb, f64) {
    gradient(stops, (p.angle(0.5, 0.5) / 360.0 - turns).rem_euclid(1.0) * 255.0)
}

/// Repeats: fade from `a` to `b`, hold, fade back, hold. `times` are those four, in seconds.
fn fade(a: Rgb, b: Rgb, times: [f64; 4], t: f64) -> Rgb {
    let mut t = t % times.iter().sum::<f64>();
    for (i, &d) in times.iter().enumerate() {
        if t < d {
            return match i {
                0 => mix(a, b, t / d),
                1 => b,
                2 => mix(b, a, t / d),
                _ => a,
            };
        }
        t -= d;
    }
    a
}

/// Smooth random surface between 0 and 1.
fn noise(x: f64, y: f64) -> f64 {
    let at = |x: f64, y: f64| ((x * 127.1 + y * 311.7).sin() * 43758.5453).rem_euclid(1.0);
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |v: f64| v * v * (3.0 - 2.0 * v);
    let (u, v) = (ease(x - x0), ease(y - y0));
    let top = at(x0, y0) * (1.0 - u) + at(x0 + 1.0, y0) * u;
    let bottom = at(x0, y0 + 1.0) * (1.0 - u) + at(x0 + 1.0, y0 + 1.0) * u;
    top * (1.0 - v) + bottom * v
}

fn local_time() -> (f64, f64, f64) {
    // Safe: both pointers are valid for the call, and an all-zero tm is a valid value.
    let tm = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        #[cfg(unix)]
        libc::localtime_r(&now, &mut tm);
        #[cfg(windows)]
        libc::localtime_s(&mut tm, &now);
        tm
    };
    (tm.tm_hour as f64, tm.tm_min as f64, tm.tm_sec as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Layout;
    use crate::layout::resolve;

    fn play(kind: EffectKind, layout: &[Option<Rect>], ms: std::ops::Range<u64>) -> Vec<Vec<Rgb>> {
        let mut p = Player::new(&Effect { kind, ..Effect::default() });
        ms.step_by(40).map(|t| p.render(t, layout)).collect()
    }
    fn at(kind: EffectKind, ms: u64) -> Vec<Rgb> {
        play(kind, &resolve(&Layout::default()), 0..ms + 1).pop().unwrap()
    }

    #[test]
    fn every_effect_plays_on_any_strip() {
        let one = Some(Rect { hmin: 0.0, hmax: 1.0, vmin: 0.0, vmax: 1.0 });
        let real = resolve(&Layout::default());
        for &kind in EffectKind::ALL {
            for n in [1, 2, 3, 9, 700] {
                assert!(play(kind, &vec![one; n], 0..20_000).iter().all(|f| f.len() == n), "{kind:?} {n}");
            }
            let frames = play(kind, &real, 0..12_000);
            assert!(frames.iter().any(|f| f.iter().any(|c| *c != BLACK)), "{kind:?} never lights up");
            // The clock follows the real time, not the simulated one.
            assert!(kind == LightClock || frames.iter().any(|f| *f != frames[0]), "{kind:?} never moves");
        }
    }

    #[test]
    fn known_moments() {
        assert_eq!(at(RainbowMood, 0), vec![[255, 0, 0]; 114]);
        assert_eq!(at(LedTest, 520), vec![[0, 255, 0]; 114]);
        assert_eq!(at(CinemaDim, 8000), vec![[136, 97, 7]; 114]);
        assert_eq!(at(Breath, 3040), vec![[255; 3]; 114]);
        let police = at(PoliceSolid, 0);
        assert_eq!((police[0], police[56], police[57], police[113]), ([255, 0, 0], [255, 0, 0], [0, 0, 255], [0, 0, 255]));
        assert_eq!(at(Snake, 0).iter().filter(|c| **c != BLACK).count(), 11);
        // Germany: black on top, gold at the bottom.
        let flag = at(Flags, 0);
        assert_eq!((flag[30], flag[90]), (BLACK, [255, 204, 0]));
    }

    #[test]
    fn swirl_covers_the_wheel_and_turns() {
        let hues = |f: Vec<Rgb>| f.iter().map(|c| (hue_of(*c) * 6.0) as u8).collect::<std::collections::BTreeSet<_>>();
        assert!(hues(at(RainbowSwirl, 0)).len() >= 5);
        assert_ne!(at(RainbowSwirl, 0), at(RainbowSwirl, 5000));
    }

    #[test]
    fn speed_and_color() {
        let layout = resolve(&Layout::default());
        let run = |speed, ms: u64| {
            let mut p = Player::new(&Effect { kind: RainbowMood, speed, color: None });
            (0..=ms).step_by(40).map(|t| p.render(t, &layout)).last().unwrap()[0]
        };
        assert_eq!(run(2.0, 10_000), run(1.0, 20_000));
        let mut p = Player::new(&Effect { kind: Snake, speed: 1.0, color: Some([0, 0, 200]) });
        assert!(p.render(0, &layout).contains(&[0, 0, 200]));
    }
}
