//! Averages the picture behind each LED.
use crate::config::{Mapping, Rect, Rgb};

/// BGRA picture.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
}
impl Frame<'_> {
    pub fn pixel(&self, x: usize, y: usize) -> Rgb {
        let i = y * self.stride + x * 4;
        [self.data[i + 2], self.data[i + 1], self.data[i]]
    }
    pub fn valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.stride >= self.width * 4
            && self.data.len() >= self.stride * (self.height - 1) + self.width * 4
    }
}

/// Part of the picture in use, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Pixel span of a fraction range: at least one pixel, never outside.
fn span(min: f32, max: f32, start: usize, len: usize) -> std::ops::Range<usize> {
    let a = ((min * len as f32).round() as usize).min(len - 1);
    let b = ((max * len as f32).round() as usize).clamp(a + 1, len);
    start + a..start + b
}

/// `area` is the picture without its black bars. With `fixed`, the picture with them, lights
/// stay in place along their own edge and only move away from the bars.
pub fn sample(
    f: &Frame,
    area: Area,
    fixed: Option<Area>,
    leds: &[Option<Rect>],
    mapping: Mapping,
    out: &mut Vec<Rgb>,
) {
    let region = |r: &Rect| {
        let mut area = area;
        if let Some(all) = fixed {
            let (x, y) = (r.hmin.min(1.0 - r.hmax), r.vmin.min(1.0 - r.vmax));
            if y + 1e-6 < x {
                (area.x, area.w) = (all.x, all.w);
            } else if x + 1e-6 < y {
                (area.y, area.h) = (all.y, all.h);
            }
        }
        let (xs, ys) = (span(r.hmin, r.hmax, area.x, area.w), span(r.vmin, r.vmax, area.y, area.h));
        average(f, xs, ys, mapping)
    };
    out.clear();
    if mapping == Mapping::Screen {
        let all = region(&Rect { hmin: 0.0, hmax: 1.0, vmin: 0.0, vmax: 1.0 });
        out.extend(leds.iter().map(|l| if l.is_some() { all } else { [0; 3] }));
    } else {
        out.extend(leds.iter().map(|l| l.as_ref().map_or([0; 3], &region)));
    }
}

fn average(f: &Frame, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>, mapping: Mapping) -> Rgb {
    let n = (xs.len() * ys.len()) as u64;
    let rows = ys.map(|y| f.data[y * f.stride + xs.start * 4..y * f.stride + xs.end * 4].as_chunks::<4>().0);
    match mapping {
        Mapping::Mean | Mapping::Screen => sum(rows, |v| v).map(|v| (v / n) as u8),
        Mapping::Squared => sum(rows, |v| v * v).map(|v| (v as f64 / n as f64).sqrt() as u8),
        Mapping::Dominant => {
            let key = |p: &[u8; 4]| (p[2] as usize >> 4) << 8 | (p[1] as usize >> 4) << 4 | p[0] as usize >> 4;
            let mut counts = [0u32; 4096];
            let mut best = (0, 0);
            for p in rows.clone().flatten() {
                let k = key(p);
                counts[k] += 1;
                best = best.max((counts[k], k));
            }
            let mut s = [0u64; 3];
            for p in rows.flatten().filter(|p| key(p) == best.1) {
                (0..3).for_each(|c| s[c] += p[2 - c] as u64);
            }
            s.map(|v| (v / best.0.max(1) as u64) as u8)
        }
    }
}

/// Adds up red, green and blue. Rows are summed in 32 bits, which the processor does many at a time.
fn sum<'a>(rows: impl Iterator<Item = &'a [[u8; 4]]>, f: impl Fn(u32) -> u32) -> [u64; 3] {
    let mut all = [0u64; 3];
    for row in rows {
        let mut s = [0u32; 4];
        for p in row {
            (0..4).for_each(|c| s[c] += f(p[c] as u32));
        }
        (0..3).for_each(|c| all[c] += s[2 - c] as u64);
    }
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{config::Layout, layout::resolve};

    /// Builds a picture with 12 spare bytes per row.
    pub(crate) fn picture(w: usize, h: usize, at: impl Fn(usize, usize) -> Rgb) -> (Vec<u8>, usize) {
        let stride = w * 4 + 12;
        let mut d = vec![0xEE; stride * h];
        for y in 0..h {
            for x in 0..w {
                let [r, g, b] = at(x, y);
                d[y * stride + x * 4..][..4].copy_from_slice(&[b, g, r, 255]);
            }
        }
        (d, stride)
    }
    fn run(w: usize, h: usize, leds: &[Option<Rect>], m: Mapping, at: impl Fn(usize, usize) -> Rgb) -> Vec<Rgb> {
        let (data, stride) = picture(w, h, at);
        let mut out = vec![];
        let f = Frame { data: &data, width: w, height: h, stride };
        sample(&f, Area { x: 0, y: 0, w, h }, None, leds, m, &mut out);
        out
    }
    const FULL: Rect = Rect { hmin: 0.0, hmax: 1.0, vmin: 0.0, vmax: 1.0 };

    #[test]
    fn halves() {
        let mut l = Layout::default();
        l.off.push(3);
        let c = run(320, 180, &resolve(&l), Mapping::Mean, |x, _| if x < 160 { [255, 0, 0] } else { [0, 0, 255] });
        assert_eq!((c[0], c[57], c[3]), ([255, 0, 0], [0, 0, 255], [0, 0, 0]));
    }

    #[test]
    fn mappings() {
        let bw = |x: usize, _| [if x == 0 { 0 } else { 255 }; 3];
        assert_eq!(run(2, 1, &[Some(FULL)], Mapping::Mean, bw)[0], [127; 3]);
        assert_eq!(run(2, 1, &[Some(FULL)], Mapping::Squared, bw)[0], [180; 3]);
        let rg = |x: usize, _| if x < 6 { [0, 255, 0] } else { [255, 0, 0] };
        assert_eq!(run(10, 1, &[Some(FULL)], Mapping::Dominant, rg)[0], [0, 255, 0]);
    }

    #[test]
    fn tiny_regions() {
        let at = |x: usize, _| [x as u8, 0, 0];
        let thin = Rect { hmin: 0.5, hmax: 0.5001, ..FULL };
        assert_eq!(run(100, 2, &[Some(thin)], Mapping::Mean, at)[0], [50, 0, 0]);
        let edge = Rect { hmin: 1.0, hmax: 1.0, ..FULL };
        assert_eq!(run(100, 2, &[Some(edge)], Mapping::Mean, at)[0], [99, 0, 0]);
        for m in [Mapping::Mean, Mapping::Squared, Mapping::Dominant, Mapping::Screen] {
            assert_eq!(run(1, 1, &[Some(FULL)], m, |_, _| [9, 8, 7])[0], [9, 8, 7]);
        }
    }

    #[test]
    fn lights_can_stay_in_place_beside_bars() {
        // Left half red, right half blue, with bars on the left and right.
        let (data, stride) = picture(100, 60, |x, _| match x {
            0..30 | 70..100 => [0; 3],
            30..50 => [255, 0, 0],
            _ => [0, 0, 255],
        });
        let f = Frame { data: &data, width: 100, height: 60, stride };
        let (all, inside) = (Area { x: 0, y: 0, w: 100, h: 60 }, Area { x: 30, y: 0, w: 40, h: 60 });
        let top = Some(Rect { hmin: 0.1, hmax: 0.2, vmin: 0.0, vmax: 0.1 });
        let left = Some(Rect { hmin: 0.0, hmax: 0.1, vmin: 0.4, vmax: 0.5 });
        let mut out = vec![];
        sample(&f, inside, None, &[top, left], Mapping::Mean, &mut out);
        assert_eq!(out, [[255, 0, 0]; 2]);
        sample(&f, inside, Some(all), &[top, left], Mapping::Mean, &mut out);
        assert_eq!(out, [[0; 3], [255, 0, 0]]);
    }
}
