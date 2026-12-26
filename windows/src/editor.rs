//! Edits where single lights look, on top of the generated layout.
use backlight_engine::config::{Layout, Rect};
use backlight_engine::layout::resolve;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}
impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    pub fn of(self, r: &Rect) -> f32 {
        match self {
            Edge::Left => r.hmin,
            Edge::Right => r.hmax,
            Edge::Top => r.vmin,
            Edge::Bottom => r.vmax,
        }
    }
    /// Never lets a region vanish or leave the screen.
    fn set(self, r: &mut Rect, v: f32) {
        const MIN: f32 = 0.005;
        match self {
            Edge::Left => r.hmin = v.max(0.0).min(r.hmax - MIN),
            Edge::Right => r.hmax = v.min(1.0).max(r.hmin + MIN),
            Edge::Top => r.vmin = v.max(0.0).min(r.vmax - MIN),
            Edge::Bottom => r.vmax = v.min(1.0).max(r.vmin + MIN),
        }
    }
}

struct Drag {
    edges: Vec<Edge>,
    from: (f32, f32),
    last: (f32, f32),
    moved: bool,
}

pub struct Editor {
    pub layout: Layout,
    pub selection: BTreeSet<usize>,
    /// A change waiting for the user to agree to lose lights placed by hand.
    pub pending: Option<Layout>,
    anchor: usize,
    undo: Vec<Layout>,
    redo: Vec<Layout>,
    drag: Option<Drag>,
}

pub fn has_manual_changes(l: &Layout) -> bool {
    !l.off.is_empty() || !l.overrides.is_empty()
}
fn cleared(l: &Layout) -> Layout {
    Layout { off: vec![], overrides: Default::default(), ..l.clone() }
}
fn round4(v: f32) -> f32 {
    (v * 10_000.0).round() / 10_000.0
}

impl Editor {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            selection: BTreeSet::new(),
            pending: None,
            anchor: 0,
            undo: vec![],
            redo: vec![],
            drag: None,
        }
    }

    /// Follows changes made elsewhere, such as setup.
    pub fn sync(&mut self, new: &Layout) {
        if *new != self.layout {
            self.layout = new.clone();
            self.trim();
            (self.undo, self.redo) = (vec![], vec![]);
        }
    }
    fn trim(&mut self) {
        let n = self.count();
        self.selection.retain(|&i| i < n);
    }

    pub fn count(&self) -> usize {
        self.layout.slots().saturating_sub(self.layout.gap_len as usize)
    }

    /// Places of all lights, including ones that are switched off.
    pub fn rects(&self) -> Vec<Rect> {
        resolve(&Layout { off: vec![], ..self.layout.clone() }).into_iter().flatten().collect()
    }
    pub fn is_off(&self, led: usize) -> bool {
        self.layout.off.contains(&(led as u16))
    }

    // Selecting

    pub fn select(&mut self, led: Option<usize>, extending: bool) {
        let Some(led) = led.filter(|&i| i < self.count()) else { return self.selection.clear() };
        if extending && !self.selection.is_empty() {
            self.selection.extend(self.anchor.min(led)..=self.anchor.max(led));
        } else {
            self.selection = [led].into();
            self.anchor = led;
        }
    }

    /// Moves the selection along the strip, wrapping at the ends.
    pub fn step(&mut self, by: i32, extending: bool) {
        let n = self.count() as i32;
        let from = if by > 0 { self.selection.last() } else { self.selection.first() };
        let to = from.map_or(0, |&f| (f as i32 + by).rem_euclid(n.max(1)));
        self.select(Some(to as usize), extending);
    }

    // Dragging. Places are fractions of the picture, `reach` is a few pixels in the same units.

    pub fn press(&mut self, at: (f32, f32), reach: (f32, f32), extending: bool) {
        let rects = self.rects();
        let hits = |i: &usize| {
            let r = &rects[*i];
            !self.is_off(*i) && (r.hmin..=r.hmax).contains(&at.0) && (r.vmin..=r.vmax).contains(&at.1)
        };
        // Selected lights win, so overlapping regions stay easy to drag.
        let led = self.selection.iter().copied().find(hits).or_else(|| (0..rects.len()).find(hits));
        if extending || led.is_none_or(|l| !self.selection.contains(&l)) {
            self.select(led, extending);
        }
        let mut edges = vec![];
        if let Some(r) = led.map(|l| rects[l]) {
            let (x, y) = (reach.0.min((r.hmax - r.hmin) / 4.0), reach.1.min((r.vmax - r.vmin) / 4.0));
            if at.0 - r.hmin < x {
                edges.push(Edge::Left)
            } else if r.hmax - at.0 < x {
                edges.push(Edge::Right)
            }
            if at.1 - r.vmin < y {
                edges.push(Edge::Top)
            } else if r.vmax - at.1 < y {
                edges.push(Edge::Bottom)
            }
        }
        self.drag = Some(Drag { edges, from: at, last: at, moved: false });
    }

    /// Returns a layout to try.
    pub fn drag(&mut self, at: (f32, f32), reach: (f32, f32)) -> Option<Layout> {
        let d = self.drag.as_mut()?;
        if !d.moved && (at.0 - d.from.0).abs() < reach.0 / 2.0 && (at.1 - d.from.1).abs() < reach.1 / 2.0 {
            return None;
        }
        if !d.moved {
            self.undo.push(self.layout.clone());
            self.redo.clear();
            d.moved = true;
        }
        let (dh, dv) = (at.0 - d.last.0, at.1 - d.last.1);
        d.last = at;
        let edges = d.edges.clone();
        if edges.is_empty() { Some(self.moved(dh, dv)) } else { Some(self.resized(&edges, dh, dv)) }
    }
    pub fn release(&mut self) {
        if self.drag.take().is_some_and(|d| d.moved) && self.undo.last() == Some(&self.layout) {
            self.undo.pop();
        }
    }

    // Changes. Each returns the layout to try; `accept` makes it current.

    fn edited(&self, change: impl Fn(&mut Rect)) -> Layout {
        let rects = self.rects();
        let mut l = self.layout.clone();
        for &led in &self.selection {
            let mut r = rects[led];
            change(&mut r);
            let r = Rect { hmin: round4(r.hmin), hmax: round4(r.hmax), vmin: round4(r.vmin), vmax: round4(r.vmax) };
            if r != rects[led] {
                l.overrides.insert(led as u16, r);
            }
        }
        l
    }
    pub fn moved(&self, dh: f32, dv: f32) -> Layout {
        self.edited(|r| {
            let (h, v) = (dh.max(-r.hmin).min(1.0 - r.hmax), dv.max(-r.vmin).min(1.0 - r.vmax));
            *r = Rect { hmin: r.hmin + h, hmax: r.hmax + h, vmin: r.vmin + v, vmax: r.vmax + v };
        })
    }
    fn resized(&self, edges: &[Edge], dh: f32, dv: f32) -> Layout {
        self.edited(|r| {
            for &e in edges {
                let d = if matches!(e, Edge::Left | Edge::Right) { dh } else { dv };
                e.set(r, e.of(r) + d);
            }
        })
    }
    /// Puts one edge of every selected light at an exact place.
    pub fn placed(&self, edge: Edge, v: f32) -> Layout {
        self.edited(|r| edge.set(r, v))
    }

    pub fn selection_is_off(&self) -> bool {
        !self.selection.is_empty() && self.selection.iter().all(|&i| self.is_off(i))
    }
    pub fn toggled(&self) -> Layout {
        let mut l = self.layout.clone();
        l.off.retain(|&i| !self.selection.contains(&(i as usize)));
        if !self.selection_is_off() {
            l.off.extend(self.selection.iter().map(|&i| i as u16));
            l.off.sort();
        }
        l
    }
    pub fn reset(&self) -> Layout {
        let mut l = self.layout.clone();
        l.off.retain(|&i| !self.selection.contains(&(i as usize)));
        l.overrides.retain(|&i, _| !self.selection.contains(&(i as usize)));
        l
    }
    pub fn all_reset(&self) -> Layout {
        cleared(&self.layout)
    }

    /// Whether a new generated layout would move lights that were placed by hand.
    pub fn needs_consent(&self, l: &Layout) -> bool {
        let shape = |l: &Layout| {
            let counts = [l.top, l.bottom, l.left, l.right, l.gap_len, l.gap_pos, l.position];
            (counts, l.reverse, l.corners.clone())
        };
        has_manual_changes(&self.layout) && (shape(l) != shape(&self.layout) || !has_manual_changes(l))
    }
    /// The waiting change, without the lights placed by hand.
    pub fn agreed(&mut self) -> Option<Layout> {
        self.pending.take().map(|l| cleared(&l))
    }

    pub fn accept(&mut self, l: Layout) {
        if l != self.layout {
            let old = std::mem::replace(&mut self.layout, l);
            if self.drag.is_none() {
                self.undo.push(old);
                self.redo.clear();
            }
            self.trim();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undone(&self) -> Option<Layout> {
        self.undo.last().cloned()
    }
    pub fn redone(&self) -> Option<Layout> {
        self.redo.last().cloned()
    }
    /// Makes the result of `undone` or `redone` current.
    pub fn travel(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(l) = from.pop() {
            to.push(std::mem::replace(&mut self.layout, l));
            self.trim();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: (f32, f32) = (0.01, 0.01);
    fn editor() -> Editor {
        Editor::new(Layout::default())
    }
    fn middle(r: Rect) -> (f32, f32) {
        ((r.hmin + r.hmax) / 2.0, (r.vmin + r.vmax) / 2.0)
    }

    #[test]
    fn selecting() {
        let mut e = editor();
        e.select(Some(5), false);
        e.select(Some(8), true);
        assert_eq!(e.selection, (5..=8).collect());
        e.step(1, false);
        assert_eq!(e.selection, [9].into());
        e.select(Some(113), false);
        e.step(1, false);
        assert_eq!(e.selection, [0].into());
        e.select(Some(500), false);
        assert!(e.selection.is_empty());
    }

    #[test]
    fn dragging_moves_and_undoes_as_one_step() {
        let mut e = editor();
        let start = e.rects()[30];
        let (x, y) = middle(start);
        e.press((x, y), REACH, false);
        assert_eq!(e.selection.len(), 1);
        for i in 1..=5 {
            let l = e.drag((x, y + i as f32 * 0.02), REACH).unwrap();
            e.accept(l);
        }
        e.release();
        let led = *e.selection.first().unwrap();
        assert!((e.rects()[led].vmin - start.vmin - 0.1).abs() < 0.001);
        assert!(e.undone().is_some());
        e.travel(true);
        assert_eq!(e.layout, Layout::default());
        assert!(!e.can_undo() && e.can_redo());
        e.travel(false);
        assert_eq!(e.layout.overrides.len(), 1);
    }

    #[test]
    fn edges_stay_on_the_screen_and_apart() {
        let mut e = editor();
        e.select(Some(30), false);
        let l = e.placed(Edge::Left, 2.0);
        let r = l.overrides[&30];
        assert!(r.hmin < r.hmax && r.hmax <= 1.0);
        let l = e.moved(-5.0, -5.0);
        assert_eq!((l.overrides[&30].hmin, l.overrides[&30].vmin), (0.0, 0.0));
        assert!(l.validate().is_ok());
    }

    #[test]
    fn off_reset_and_consent() {
        let mut e = editor();
        e.select(Some(3), false);
        let l = e.toggled();
        assert_eq!(l.off, [3]);
        e.accept(l);
        assert!(e.selection_is_off() && e.toggled().off.is_empty());
        assert_eq!(e.rects().len(), 114);
        assert!(e.needs_consent(&Layout { top: 30, ..e.layout.clone() }));
        assert!(!e.needs_consent(&Layout { hdepth: 0.2, ..e.layout.clone() }));
        e.pending = Some(Layout { top: 30, ..e.layout.clone() });
        assert_eq!(e.agreed().unwrap(), Layout { top: 30, ..Layout::default() });
        assert_eq!(e.reset(), Layout::default());
    }
}
