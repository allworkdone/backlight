//! Where each LED looks on the screen. Follows Hyperion's classic layout.
use crate::config::{ConfigError, Layout, Rect};

fn rect(hmin: f32, hmax: f32, vmin: f32, vmax: f32) -> Rect {
    let r = |v: f32| (v.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    Rect { hmin: r(hmin), hmax: r(hmax), vmin: r(vmin), vmax: r(vmax) }
}

/// One rectangle per LED in wiring order, before per-light changes.
pub fn generate(l: &Layout) -> Vec<Rect> {
    let c = &l.corners;
    let gap_v = l.edge_gap / 2.0;
    let gap_h = gap_v / (16.0 / 9.0);
    let o = l.overlap;
    let mut out = Vec::with_capacity(l.slots());

    // Clockwise from top left. Along the edge: a..b, across it: from the line inwards.
    let step = |from: f32, to: f32, n: u16| (to - from) / n as f32;
    for i in 0..l.top {
        let i = i as f32;
        let sh = step(c.tl[0], c.tr[0] - 2.0 * gap_h, l.top);
        let v = c.tl[1] + step(c.tl[1], c.tr[1], l.top) * i;
        let h = c.tl[0] + gap_h + sh * i;
        out.push(rect(h - o, h + sh + o, v, v + l.hdepth));
    }
    for i in 0..l.right {
        let i = i as f32;
        let sv = step(c.tr[1], c.br[1] - 2.0 * gap_v, l.right);
        let h = c.tr[0] + step(c.tr[0], c.br[0], l.right) * (i + 1.0);
        let v = c.tr[1] + gap_v + sv * i;
        out.push(rect(h - l.vdepth, h, v - o, v + sv + o));
    }
    for i in (0..l.bottom).rev() {
        let i = i as f32;
        let sh = step(c.bl[0], c.br[0] - 2.0 * gap_h, l.bottom);
        let v = c.bl[1] + step(c.bl[1], c.br[1], l.bottom) * i;
        let h = c.bl[0] + gap_h + sh * i;
        out.push(rect(h - o, h + sh + o, v - l.hdepth, v));
    }
    for i in (0..l.left).rev() {
        let i = i as f32;
        let sv = step(c.tl[1], c.bl[1] - 2.0 * gap_v, l.left);
        let h = c.tl[0] + step(c.tl[0], c.bl[0], l.left) * i;
        let v = c.tl[1] + gap_v + sv * i;
        out.push(rect(h, h + l.vdepth, v - o, v + sv + o));
    }

    let start = (l.gap_pos as usize).min(out.len());
    let end = (start + l.gap_len as usize).min(out.len());
    out.drain(start..end);
    if !out.is_empty() {
        let n = out.len();
        out.rotate_left(l.position as usize % n);
    }
    if l.reverse {
        out.reverse();
    }
    out
}

/// The final layout. `None` is a light that stays off.
pub fn resolve(l: &Layout) -> Vec<Option<Rect>> {
    generate(l)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let i = i as u16;
            if l.off.contains(&i) { None } else { Some(l.overrides.get(&i).copied().unwrap_or(r)) }
        })
        .collect()
}

/// First LED after each corner in wiring direction, and the last LED in use.
#[derive(Debug, Clone, Copy)]
pub struct Marks {
    pub tl: u16,
    pub tr: u16,
    pub br: u16,
    pub bl: u16,
    pub last: u16,
}

impl Marks {
    /// The marks that produce `l`, or `None` if an edge has no lights.
    pub fn of(l: &Layout) -> Option<Self> {
        let sides = [l.top, l.right, l.bottom, l.left];
        let slots: Vec<usize> = (0..4).flat_map(|e| std::iter::repeat_n(e, sides[e] as usize)).collect();
        let gap = l.gap_pos as usize..(l.gap_pos + l.gap_len) as usize;
        let mut keep: Vec<usize> = (0..slots.len()).filter(|i| !gap.contains(i)).collect();
        if keep.is_empty() {
            return None;
        }
        let n = keep.len();
        keep.rotate_left(l.position as usize % n);
        if l.reverse {
            keep.reverse();
        }
        let led = |edge: usize| {
            let on = keep.iter().enumerate().filter(|(_, s)| slots[**s] == edge);
            let first = if l.reverse { on.max_by_key(|x| x.1) } else { on.min_by_key(|x| x.1) };
            first.map(|x| x.0 as u16)
        };
        // The edge that begins at each corner in wiring direction.
        let [tl, tr, br, bl] = if l.reverse { [3, 0, 1, 2] } else { [0, 1, 2, 3] };
        Some(Self { tl: led(tl)?, tr: led(tr)?, br: led(br)?, bl: led(bl)?, last: n as u16 - 1 })
    }
}

pub fn from_marks(m: Marks, base: &Layout) -> Result<Layout, ConfigError> {
    const BAD: ConfigError = ConfigError::Range("corner order");
    // Corners in screen order, walked in wiring order starting at the lowest index.
    let idx = [m.tl, m.tr, m.br, m.bl];
    let first = (0..4).min_by_key(|&i| idx[i]).unwrap();
    let walk = |dir: usize| [0, 1, 2, 3].map(|k| (first + dir * k) % 4);
    let ascending = |w: [usize; 4]| w.windows(2).all(|p| idx[p[0]] < idx[p[1]]);
    let (w, reverse) = if ascending(walk(1)) {
        (walk(1), false)
    } else if ascending(walk(3)) {
        (walk(3), true)
    } else {
        return Err(BAD);
    };
    if m.last < idx[w[3]] {
        return Err(BAD);
    }

    // len[k] is the edge that starts at corner w[k] in wiring direction.
    let head = idx[w[0]];
    let mut tail = m.last + 1 - idx[w[3]];
    let mut len = [0u16; 4];
    for k in 0..3 {
        len[k] = idx[w[k + 1]] - idx[w[k]];
    }
    // Lights are evenly spaced, so opposite edges hold about the same number. Many more
    // means the strip overlaps itself there, and those extra lights stay off.
    if head + tail > len[1] + (len[1] / 10).max(2) {
        tail = len[1].saturating_sub(head).max(1);
    }
    len[3] = (head + tail).max(len[1]);
    let gap = len[3] - head - tail;

    // Edge numbering is clockwise: 0 top, 1 right, 2 bottom, 3 left.
    let mut edges = [0u16; 4];
    for k in 0..4 {
        let edge = if reverse { (w[k] + 3) % 4 } else { w[k] };
        edges[edge] = len[k];
    }
    let split = if reverse { (w[3] + 3) % 4 } else { w[3] };
    let before: u16 = edges[..split].iter().sum();
    let total: u16 = edges.iter().sum();
    let used = total - gap;
    // Clockwise, the split edge holds tail, gap, head (or head, gap, tail when reversed).
    let gap_pos = before + if reverse { head } else { tail };
    let position = gap_pos % used;
    Ok(Layout {
        top: edges[0],
        right: edges[1],
        bottom: edges[2],
        left: edges[3],
        gap_len: gap,
        gap_pos: if gap == 0 { 0 } else { gap_pos },
        position,
        reverse,
        off: vec![],
        overrides: Default::default(),
        ..base.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &Rect, b: &Rect) -> bool {
        [(a.hmin, b.hmin), (a.hmax, b.hmax), (a.vmin, b.vmin), (a.vmax, b.vmax)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 0.00015)
    }
    fn marks(tl: u16, tr: u16, br: u16, bl: u16, last: u16) -> Layout {
        from_marks(Marks { tl, tr, br, bl, last }, &Layout::default()).unwrap()
    }

    #[test]
    fn matches_hyperion() {
        let want: Vec<Rect> = serde_json::from_str(include_str!("../tests/fixtures/leds.json")).unwrap();
        let got = generate(&Layout::default());
        assert_eq!(got.len(), 114);
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            assert!(near(g, w), "{i}: {g:?} {w:?}");
        }
        assert_eq!(want.len(), 114);
    }

    #[test]
    fn marks_known_kit() {
        assert_eq!(marks(21, 57, 78, 0, 113), Layout::default());
    }

    #[test]
    fn marks_mid_edge() {
        let l = marks(39, 75, 96, 18, 113);
        assert_eq!((l.top, l.right, l.bottom, l.left, l.gap_len), (36, 21, 36, 21, 0));
        let r = generate(&l);
        assert!((r[0].hmax - r[113].hmin).abs() < 0.001 && r[0].vmax == 1.0);
        assert_eq!((r[39].hmin, r[39].vmin), (0.0, 0.0));
    }

    #[test]
    fn marks_reversed() {
        // Mirror of the known kit: starts bottom right, runs up, left, down, right.
        let l = marks(57, 21, 0, 78, 113);
        assert!(l.reverse);
        for (m, r) in generate(&l).iter().zip(generate(&Layout::default())) {
            assert!(near(m, &Rect { hmin: 1.0 - r.hmax, hmax: 1.0 - r.hmin, ..r }), "{m:?} {r:?}");
        }
    }

    #[test]
    fn marks_with_gap() {
        let l = marks(21, 57, 78, 0, 109);
        assert_eq!((l.bottom, l.gap_len), (36, 4));
        let r = generate(&l);
        assert_eq!(r.len(), 110);
        assert!((r[109].hmin - 4.0 / 36.0).abs() < 0.001 && r[109].vmax == 1.0);
        assert_eq!((r[0].hmin, r[0].vmax), (0.0, 1.0));
    }

    #[test]
    fn overlapping_lights_stay_off() {
        // Marks from a real setup, where the last mark went past the overlap.
        let l = marks(21, 56, 78, 1, 145);
        assert_eq!((l.top, l.right, l.bottom, l.left, l.gap_len), (35, 22, 35, 20, 0));
        assert_eq!(generate(&l).len(), 112);
    }

    #[test]
    fn marks_survive_a_round_trip() {
        for m in [[21, 57, 78, 0, 113], [39, 75, 96, 18, 113], [57, 21, 0, 78, 113], [21, 57, 78, 0, 109], [60, 24, 3, 81, 113]] {
            let l = marks(m[0], m[1], m[2], m[3], m[4]);
            let back = Marks::of(&l).unwrap();
            assert_eq!([back.tl, back.tr, back.br, back.bl, back.last], m);
        }
        assert!(Marks::of(&Layout { left: 0, ..Layout::default() }).is_none());
    }

    #[test]
    fn marks_out_of_order() {
        assert!(from_marks(Marks { tl: 0, tr: 50, br: 20, bl: 70, last: 113 }, &Layout::default()).is_err());
        assert!(from_marks(Marks { tl: 21, tr: 57, br: 78, bl: 0, last: 60 }, &Layout::default()).is_err());
    }

    #[test]
    fn overrides_and_off() {
        let mut l = Layout::default();
        let r = Rect { hmin: 0.1, hmax: 0.2, vmin: 0.3, vmax: 0.4 };
        l.overrides.insert(37, r);
        l.off.push(5);
        let (got, base) = (resolve(&l), generate(&l));
        for i in 0..114 {
            let want = match i {
                37 => Some(r),
                5 => None,
                _ => Some(base[i]),
            };
            assert_eq!(got[i], want);
        }
    }
}
