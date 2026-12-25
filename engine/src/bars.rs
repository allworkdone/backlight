//! Finds black bars around a film. Detection follows Hyperion 2.0.16.
use crate::config::{BarMode, Bars};
use crate::sample::{Area, Frame};

/// Bar sizes in pixels: top and bottom, left and right.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Border {
    horizontal: usize,
    vertical: usize,
}

pub struct BarDetector {
    cfg: Bars,
    limit: u16,
    size: (usize, usize),
    current: Border,
    previous: Option<Border>,
    consistent: u32,
    inconsistent: u32,
    settled: bool,
}

impl BarDetector {
    pub fn new(c: &Bars) -> Self {
        Self {
            cfg: c.clone(),
            limit: (c.threshold * 255.0).ceil() as u16,
            size: (0, 0),
            current: Border::default(),
            previous: None,
            consistent: 0,
            inconsistent: 0,
            settled: true,
        }
    }

    /// Returns `area` without its black bars.
    pub fn update(&mut self, f: &Frame, area: Area) -> Area {
        if !self.cfg.enabled || area.w < 3 || area.h < 3 {
            return area;
        }
        if self.size != (area.w, area.h) {
            *self = Self { size: (area.w, area.h), ..Self::new(&self.cfg) };
        }
        // Nothing found (a black picture) leaves the current bars alone.
        let found = self.detect(f, area);
        if let Some(b) = found {
            self.settle(b);
        }
        self.settled = found.is_none_or(|b| b == self.current);
        let widen = |n: usize| if n == 0 { 0 } else { n + self.cfg.blur as usize };
        let v = widen(self.current.horizontal).min((area.h - 1) / 2);
        let h = widen(self.current.vertical).min((area.w - 1) / 2);
        Area { x: area.x + h, y: area.y + v, w: area.w - 2 * h, h: area.h - 2 * v }
    }

    /// Whether seeing the same picture again would change nothing.
    pub fn settled(&self) -> bool {
        self.settled
    }

    fn settle(&mut self, b: Border) {
        if self.previous == Some(b) {
            self.consistent += 1;
            self.inconsistent = 0;
        } else {
            self.inconsistent += 1;
            if self.previous.is_some() && self.inconsistent <= self.cfg.max_inconsistent {
                return;
            }
            self.previous = Some(b);
            self.consistent = 0;
        }
        if self.current == b {
            self.inconsistent = 0;
        } else if self.consistent >= self.cfg.hold_frames {
            self.current = b;
        }
    }

    fn detect(&self, f: &Frame, a: Area) -> Option<Border> {
        let lit = |x: usize, y: usize| f.pixel(a.x + x, a.y + y).iter().any(|&c| c as u16 >= self.limit);
        let (w, h) = (a.w, a.h);
        let (w3, h3) = (w / 3, h / 3);
        let (right, bottom) = (w - 1, h - 1);
        let side = || (0..w3).find(|&x| lit(right - x, h / 2) || lit(x, h3) || lit(x, h3 * 2));
        match self.cfg.mode {
            BarMode::Default => {
                let vertical = side()?;
                let horizontal = (0..h3).find(|&y| lit(w / 2, bottom - y) || lit(w3, y) || lit(w3 * 2, y))?;
                Some(Border { horizontal, vertical })
            }
            BarMode::Osd => {
                let x = side()?;
                let horizontal = (0..h3)
                    .find(|&y| lit(x, y) || lit(x, bottom - y) || lit(right - x, y) || lit(right - x, bottom - y))?;
                Some(Border { horizontal, vertical: x })
            }
            BarMode::Letterbox => {
                let (q1, q3) = (w / 4, w / 4 * 3);
                let horizontal = (0..h3).find(|&y| {
                    lit(w / 2, y) || lit(q1, y) || lit(q3, y) || lit(q1, bottom - y) || lit(q3, bottom - y)
                })?;
                Some(Border { horizontal, vertical: 0 })
            }
            BarMode::Classic => {
                let i = (0..w3.max(h3)).find(|&i| lit(i.min(w3), i.min(h3)))?;
                let (mut x, mut y) = (i.min(w3), i.min(h3));
                while x > 0 && lit(x - 1, y) {
                    x -= 1;
                }
                while y > 0 && lit(x, y - 1) {
                    y -= 1;
                }
                Some(Border { horizontal: y, vertical: x })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::tests::picture;

    const ALL: Area = Area { x: 0, y: 0, w: 320, h: 180 };

    fn feed(d: &mut BarDetector, n: usize, bar_x: usize, bar_y: usize) -> Area {
        let (data, stride) = picture(320, 180, |x, y| {
            let inside = (bar_x..320 - bar_x).contains(&x) && (bar_y..180usize.saturating_sub(bar_y)).contains(&y);
            if inside { [255; 3] } else { [0; 3] }
        });
        let f = Frame { data: &data, width: 320, height: 180, stride };
        (0..n).map(|_| d.update(&f, ALL)).last().unwrap()
    }
    fn detector(mode: BarMode) -> BarDetector {
        BarDetector::new(&Bars { mode, ..Bars::default() })
    }

    #[test]
    fn letterboxed_and_pillarboxed() {
        for mode in [BarMode::Default, BarMode::Osd, BarMode::Letterbox, BarMode::Classic] {
            let mut d = detector(mode);
            assert_eq!(feed(&mut d, 30, 0, 20), ALL);
            assert_eq!(feed(&mut d, 21, 0, 20), Area { y: 21, h: 138, ..ALL }, "{mode:?}");
        }
        let mut d = detector(BarMode::Default);
        assert_eq!(feed(&mut d, 51, 40, 0), Area { x: 41, w: 238, ..ALL });
        assert_eq!(feed(&mut detector(BarMode::Letterbox), 60, 40, 0), ALL);
    }

    #[test]
    fn odd_and_black_frames() {
        let boxed = Area { y: 21, h: 138, ..ALL };
        let mut d = detector(BarMode::Default);
        feed(&mut d, 40, 0, 20);
        feed(&mut d, 5, 0, 7);
        assert_eq!(feed(&mut d, 11, 0, 20), boxed);
        assert_eq!(feed(&mut d, 1000, 0, 180), boxed);
    }
}
