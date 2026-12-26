//! Colour calibration, with Hyperion 2.0.16's integer arithmetic.
use crate::config::{Color, Rgb};
use palette::{IntoColor, Okhsv, Srgb};

pub struct Adjuster {
    cfg: Color,
    gamma: [[u8; 256]; 3],
    backlight: f64,
    /// Brightness of single, mixed and white colours.
    level: [u32; 3],
    warmth: Rgb,
    /// Lights that are on, for the flicker guard.
    lit: Vec<bool>,
}

impl Adjuster {
    pub fn new(c: &Color) -> Self {
        let gamma = c
            .gamma
            .map(|g| std::array::from_fn(|i| ((i as f64 / 255.0).powf(g as f64) * 255.0) as u8));
        let b = c.brightness as f64;
        let comp = c.compensation as f64 / 100.0;
        let level = if c.brightness == 0 {
            [0; 3]
        } else {
            let base = if b < 50.0 { -0.09 * b + 7.5 } else { -0.04 * b + 5.0 };
            [1.0, comp + 1.0, comp * 2.0 + 1.0].map(|f| (255.0 / (base * f)).min(255.0).ceil() as u32)
        };
        let backlight = 765.0 * ((2f64.powf(c.backlight_threshold as f64 / 100.0 * 2.0) - 1.0) / 3.0);
        Self { cfg: c.clone(), gamma, backlight, level, warmth: warmth(c.temperature), lit: vec![] }
    }

    pub fn apply(&mut self, leds: &mut [Rgb]) {
        leds.iter_mut().for_each(|c| *c = self.one(*c));
        if self.cfg.turn_on > 0 {
            self.lit.resize(leds.len(), false);
            let (on, off) = (self.cfg.turn_on, self.cfg.turn_off.min(self.cfg.turn_on));
            for (c, lit) in leds.iter_mut().zip(&mut self.lit) {
                let [r, g, b] = c.map(|v| v as u32);
                let seen = (54 * r + 183 * g + 19 * b + 128) >> 8;
                *lit = seen >= if *lit { off } else { on } as u32;
                if !*lit {
                    *c = [0; 3];
                }
            }
        }
    }

    fn one(&self, mut c: Rgb) -> Rgb {
        let (sat, val) = (self.cfg.saturation_gain, self.cfg.brightness_gain);
        if sat != 1.0 || val != 1.0 {
            let mut k: Okhsv = Srgb::new(c[0], c[1], c[2]).into_format::<f32>().into_color();
            k.saturation = (k.saturation * sat).clamp(0.0, 1.0);
            k.value = (k.value * val).clamp(0.0, 1.0);
            let s: Srgb<f32> = k.into_color();
            c = [s.red, s.green, s.blue].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        for (v, table) in c.iter_mut().zip(&self.gamma) {
            *v = table[*v as usize];
        }
        c = self.lift(c);

        let [r, g, b] = c.map(|v| v as u32);
        let (nr, ng, nb) = (255 - r, 255 - g, 255 - b);
        let [one, two, three] = self.level;
        let k = &self.cfg;
        let mut out = [0u32; 3];
        for (weight, level, target) in [
            (r * ng * nb, one, k.red),
            (nr * g * nb, one, k.green),
            (nr * ng * b, one, k.blue),
            (nr * g * b, two, k.cyan),
            (r * ng * b, two, k.magenta),
            (r * g * nb, two, k.yellow),
            (r * g * b, three, k.white),
        ] {
            let weight = weight / 65025;
            for ch in 0..3 {
                out[ch] += (level * weight * target[ch] as u32 / 65025).min(255);
            }
        }
        std::array::from_fn(|i| (out[i].min(255) * self.warmth[i] as u32 / 255) as u8)
    }

    /// Keeps dark lights at the minimum backlight level.
    fn lift(&self, c: Rgb) -> Rgb {
        let sum: u32 = c.iter().map(|&v| v as u32).sum();
        if self.backlight <= 0.0 || sum as f64 >= self.backlight {
            return c;
        }
        if !self.cfg.backlight_colored {
            return [(self.backlight / 3.0).min(255.0) as u8; 3];
        }
        let c = if sum == 0 { [1; 3] } else { c };
        let scale = (self.backlight / sum.max(3) as f64) as u32;
        c.map(|v| (v as u32 * scale).min(255) as u8)
    }
}

/// The colour of white light at a temperature, by Tanner Helland's approximation.
fn warmth(kelvin: u32) -> Rgb {
    let t = (kelvin / 100) as f64;
    let warm = t <= 66.0;
    let red = if warm { 255.0 } else { 329.698727446 * (t - 60.0).powf(-0.1332047592) };
    let green =
        if warm { 99.4708025861 * t.ln() - 161.1195681661 } else { 288.1221695283 * (t - 60.0).powf(-0.0755148492) };
    let blue = match t {
        _ if t >= 66.0 => 255.0,
        _ if t <= 19.0 => 0.0,
        _ => 138.5177312231 * (t - 10.0).ln() - 305.0447927307,
    };
    [red, green, blue].map(|v| v.clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(c: Color, rgb: Rgb) -> Rgb {
        let mut l = [rgb];
        Adjuster::new(&c).apply(&mut l);
        l[0]
    }
    fn d() -> Color {
        Color::default()
    }

    #[test]
    fn defaults() {
        assert_eq!(Adjuster::new(&d()).gamma[0][128], 55);
        assert_eq!(one(d(), [255; 3]), [85; 3]);
        assert_eq!(one(d(), [255, 255, 0]), [128, 128, 0]);
        assert_eq!(one(d(), [255, 0, 0]), [255, 0, 0]);
        assert_eq!(one(d(), [0; 3]), [0; 3]);
    }

    #[test]
    fn brightness_and_calibration() {
        assert_eq!(one(Color { compensation: 0, ..d() }, [255; 3]), [255; 3]);
        assert_eq!(one(Color { brightness: 50, ..d() }, [255, 0, 0]), [85, 0, 0]);
        assert_eq!(one(Color { brightness: 0, ..d() }, [255; 3]), [0; 3]);
        assert_eq!(one(Color { red: [255, 40, 0], ..d() }, [255, 0, 0]), [255, 40, 0]);
    }

    #[test]
    fn temperature() {
        assert_eq!(warmth(6600), [255; 3]);
        let [r, g, b] = one(Color { temperature: 3000, compensation: 0, ..d() }, [255; 3]);
        assert!(r == 255 && r > g && g > b, "{r} {g} {b}");
        let [r, _, b] = one(Color { temperature: 10_000, compensation: 0, ..d() }, [255; 3]);
        assert!(b == 255 && r < b);
    }

    #[test]
    fn flicker_guard() {
        let plain = Color { gamma: [1.0; 3], compensation: 0, turn_on: 20, turn_off: 10, ..d() };
        let mut a = Adjuster::new(&plain);
        let mut see = |v: u8| {
            let mut l = [[v; 3]];
            a.apply(&mut l);
            l[0] != [0; 3]
        };
        assert_eq!([15, 25, 15, 5, 15].map(&mut see), [false, true, true, false, false]);
    }

    #[test]
    fn backlight_and_saturation() {
        let [r, g, b] = one(Color { backlight_threshold: 20, ..d() }, [0; 3]);
        assert!(r > 0 && r == g && g == b);
        let c = one(Color { saturation_gain: 0.0, ..d() }, [200, 60, 20]);
        assert!(c.iter().max().unwrap() - c.iter().min().unwrap() <= 1, "{c:?}");
    }
}
