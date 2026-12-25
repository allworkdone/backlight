//! Softens colour changes over time.
use crate::config::{Rgb, SmoothKind, Smoothing};
use std::collections::VecDeque;

pub struct Smoother {
    cfg: Smoothing,
    from: Vec<[f32; 3]>,
    to: Vec<Rgb>,
    since: u64,
    /// Decay only: earlier targets and when each one began.
    history: VecDeque<(u64, Vec<Rgb>)>,
    delayed: VecDeque<(u64, Vec<Rgb>)>,
    queued: Vec<Rgb>,
}

fn round(v: &[[f32; 3]]) -> Vec<Rgb> {
    v.iter().map(|c| c.map(|x| x.round().clamp(0.0, 255.0) as u8)).collect()
}

impl Smoother {
    pub fn new(c: &Smoothing) -> Self {
        Self {
            cfg: c.clone(),
            from: vec![],
            to: vec![],
            since: 0,
            history: VecDeque::new(),
            delayed: VecDeque::new(),
            queued: vec![],
        }
    }

    pub fn set_target(&mut self, leds: &[Rgb], now: u64) {
        if self.to == leds {
            return;
        }
        if self.to.len() != leds.len() {
            self.history.clear();
            self.from = leds.iter().map(|c| c.map(f32::from)).collect();
        } else {
            self.from = self.value(now);
        }
        self.to = leds.to_vec();
        self.since = now;
        self.history.push_back((now, self.to.clone()));
    }

    fn value(&self, now: u64) -> Vec<[f32; 3]> {
        let time = self.cfg.time_ms as f32;
        let target = || self.to.iter().map(|c| c.map(f32::from)).collect::<Vec<_>>();
        if !self.cfg.enabled {
            return target();
        }
        match self.cfg.kind {
            SmoothKind::Linear => {
                let k = (now.saturating_sub(self.since) as f32 / time).min(1.0);
                self.from
                    .iter()
                    .zip(&self.to)
                    .map(|(a, b)| std::array::from_fn(|c| a[c] + (b[c] as f32 - a[c]) * k))
                    .collect()
            }
            SmoothKind::Decay => {
                let mut sum = vec![[0f32; 3]; self.to.len()];
                let mut total = 0f32;
                for (i, (start, leds)) in self.history.iter().enumerate() {
                    let end = self.history.get(i + 1).map_or(now, |n| n.0);
                    let age = |t: u64| (now.saturating_sub(t) as f32).min(time);
                    let (old, new) = (age(*start), age(end));
                    let weight = (old - new) * (1.0 - (old + new) / 2.0 / time).powf(self.cfg.decay);
                    total += weight;
                    for (s, c) in sum.iter_mut().zip(leds) {
                        (0..3).for_each(|ch| s[ch] += c[ch] as f32 * weight);
                    }
                }
                if total <= 0.0 {
                    // Only one instant of history: show the value before it, if any.
                    let n = self.history.len();
                    let leds = if n > 1 { &self.history[n - 2].1 } else { &self.to };
                    return leds.iter().map(|c| c.map(f32::from)).collect();
                }
                sum.iter().map(|s| s.map(|v| v / total)).collect()
            }
        }
    }

    /// Whether later ticks would change nothing. Valid right after `tick`.
    pub fn settled(&self, now: u64) -> bool {
        let moving = self.cfg.enabled && now < self.since + self.cfg.time_ms as u64;
        self.delayed.is_empty() && !moving && self.history.len() <= 1
    }

    /// The colours to show now, or `None` if they have not changed.
    pub fn tick(&mut self, now: u64) -> Option<Vec<Rgb>> {
        // Keep one entry older than the window: it was still showing when the window began.
        let start = now.saturating_sub(self.cfg.time_ms as u64);
        while self.history.len() > 1 && self.history[1].0 <= start {
            self.history.pop_front();
        }
        let next = round(&self.value(now));
        if next != self.queued {
            self.queued = next.clone();
            self.delayed.push_back((now + self.cfg.delay_ms as u64, next));
        }
        let mut out = None;
        while self.delayed.front().is_some_and(|d| d.0 <= now) {
            out = self.delayed.pop_front().map(|d| d.1);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(c: Smoothing) -> Smoother {
        let mut s = Smoother::new(&c);
        s.set_target(&[[0; 3]], 0);
        s.tick(0);
        s.tick(5000);
        s.set_target(&[[200; 3]], 10_000);
        s
    }

    #[test]
    fn linear() {
        let mut s = started(Smoothing::default());
        let mid = s.tick(10_075).unwrap()[0][0];
        assert!((98..=102).contains(&mid));
        s.set_target(&[[0; 3]], 10_075);
        assert_eq!(s.tick(10_075), None);
        assert!(s.tick(10_085).unwrap()[0][0] > 80);
        let mut s = started(Smoothing::default());
        assert_eq!(s.tick(10_150).unwrap(), [[200; 3]]);
        assert_eq!(s.tick(10_200), None);
    }

    #[test]
    fn repeated_target_keeps_its_deadline() {
        let mut s = started(Smoothing::default());
        s.set_target(&[[200; 3]], 10_140);
        assert_eq!(s.tick(10_150).unwrap(), [[200; 3]]);
    }

    #[test]
    fn delay_decay_disabled_resize() {
        let mut s = started(Smoothing { enabled: false, delay_ms: 100, ..Default::default() });
        assert_eq!(s.tick(10_000), None);
        assert_eq!(s.tick(10_099), None);
        assert_eq!(s.tick(10_100).unwrap(), [[200; 3]]);

        let mut s = started(Smoothing { kind: SmoothKind::Decay, decay: 2.0, ..Default::default() });
        let mid = s.tick(10_050).unwrap()[0][0];
        assert!(mid > 0 && mid < 200, "{mid}");
        assert_eq!(s.tick(10_200).unwrap(), [[200; 3]]);

        let mut s = started(Smoothing { enabled: false, ..Default::default() });
        assert_eq!(s.tick(10_000).unwrap(), [[200; 3]]);

        let mut s = started(Smoothing::default());
        s.set_target(&[[9; 3]; 2], 10_001);
        assert_eq!(s.tick(10_001).unwrap(), [[9; 3]; 2]);
    }
}
