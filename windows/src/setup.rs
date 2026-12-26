//! Guided setup. Works on a draft; nothing is saved until it is finished.
use crate::settings::{Settings, Source};
use backlight_engine::config::{Layout, Order, Rgb};
use backlight_engine::layout::{Marks, from_marks};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Connect,
    Lights,
    LineUp,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Base {
    Red,
    Green,
    Blue,
}
#[cfg(test)]
impl Base {
    const ALL: [Base; 3] = [Base::Red, Base::Green, Base::Blue];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Expected,
    Nothing,
    Other(Base),
    /// The strip is lit, but not red.
    Another,
    PowerIsOn,
    Again,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Check {
    Red,
    Power,
    WhichColor,
    Green(Base),
    Confirmed,
    GaveUp,
}

const SPEEDS: [u32; 5] = [1_000_000, 115_200, 500_000, 921_600, 2_000_000];

pub struct Setup {
    pub step: Step,
    pub draft: Settings,
    pub check: Check,
    /// 0 to 3 are the corners, 4 is the last light.
    pub mark: usize,
    pub marks: [u16; 5],
    pub problem: Option<&'static str>,
    start_layout: Layout,
    start_marks: [u16; 5],
    attempt: usize,
    asked_power: bool,
}

fn values(m: Marks) -> [u16; 5] {
    [m.tl, m.tr, m.br, m.bl, m.last]
}

impl Setup {
    pub fn new(settings: &Settings) -> Self {
        let start_layout = settings.config.layout.clone();
        let marks = Marks::of(&start_layout).or(Marks::of(&Layout::default())).map_or([0; 5], values);
        Self {
            step: Step::Connect,
            draft: Settings { source: Source::Screen, is_on: true, ..settings.clone() },
            check: Check::Red,
            mark: 0,
            marks,
            problem: None,
            start_layout,
            start_marks: marks,
            attempt: 0,
            asked_power: false,
        }
    }

    pub fn begin_check(&mut self) {
        self.check = Check::Red;
        self.attempt = 0;
        self.asked_power = false;
        self.draft.config.device.order = Order::Rgb;
        self.draft.config.device.speed = SPEEDS[0];
    }

    pub fn answer(&mut self, a: Answer) {
        self.check = match (self.check, a) {
            (_, Answer::Again) => return self.begin_check(),
            (Check::Red, Answer::Expected) => Check::Confirmed,
            (Check::Red, Answer::Another) => Check::WhichColor,
            // The power was checked: look again before trying anything else.
            (Check::Power, Answer::PowerIsOn) => Check::Red,
            (Check::Red | Check::WhichColor, Answer::Other(Base::Red)) => Check::Confirmed,
            (Check::Red | Check::WhichColor, Answer::Other(c)) => Check::Green(c),
            (Check::Green(first), Answer::Other(second)) if first == second => Check::Red,
            (Check::Green(first), Answer::Other(second)) => {
                self.draft.config.device.order = order(first, second);
                Check::Confirmed
            }
            (_, Answer::Nothing) if !self.asked_power => {
                self.asked_power = true;
                Check::Power
            }
            (_, Answer::Nothing) => {
                self.attempt += 1;
                match SPEEDS.get(self.attempt) {
                    Some(&speed) => {
                        self.draft.config.device.speed = speed;
                        Check::Red
                    }
                    None => Check::GaveUp,
                }
            }
            (same, _) => same,
        };
    }

    pub fn total(&self) -> u16 {
        self.draft.config.device.total
    }
    /// Marks stay as they are: a number being typed passes through smaller ones.
    pub fn set_total(&mut self, n: u16) {
        self.draft.config.device.total = n.clamp(1, 2000);
    }
    pub fn position(&self) -> u16 {
        self.marks[self.mark].min(self.total() - 1)
    }
    pub fn set_position(&mut self, n: u16) {
        self.marks[self.mark] = n.min(self.total() - 1);
    }

    /// Turns the marks into a layout. Returns false, with a reason, if they make no sense.
    pub fn apply_marks(&mut self) -> bool {
        if self.marks.iter().any(|&m| m >= self.total()) {
            self.problem = Some("Some corners are past the end of the strip. Go through each one again.");
            return false;
        }
        let [tl, tr, br, bl, last] = self.marks;
        let layout = if self.marks == self.start_marks {
            Ok(self.start_layout.clone())
        } else {
            from_marks(Marks { tl, tr, br, bl, last }, &self.start_layout)
        };
        if let Ok(l) = layout {
            self.draft.config.layout = l;
            if self.draft.config.validate().is_ok() {
                self.problem = None;
                return true;
            }
        }
        self.problem = Some("The corners don’t follow the strip in order. Go through each one again.");
        false
    }

    /// Moving the corners would discard lights placed by hand.
    pub fn replaces_manual_changes(&self) -> bool {
        let l = &self.start_layout;
        !(l.off.is_empty() && l.overrides.is_empty()) && self.marks != self.start_marks
    }

    /// What the strip shows. Nothing means the live picture.
    pub fn pattern(&self) -> Option<Vec<Rgb>> {
        let total = self.total() as usize;
        match self.step {
            Step::Connect => Some(vec![[0; 3]; total]),
            Step::Lights if matches!(self.check, Check::Green(_)) => Some(vec![[0, 255, 0]; total]),
            Step::Lights => Some(vec![[255, 0, 0]; total]),
            Step::LineUp => {
                let mut leds = vec![[0; 3]; total];
                leds[self.position() as usize] = [255; 3];
                Some(leds)
            }
            Step::Done => None,
        }
    }
}

/// The wiring of a strip that shows `first` when sent red and `second` when sent green.
fn order(first: Base, second: Base) -> Order {
    use Base::*;
    match (first, second) {
        (Red, Blue) => Order::Rbg,
        (Green, Red) => Order::Grb,
        (Green, Blue) => Order::Gbr,
        (Blue, Red) => Order::Brg,
        (Blue, Green) => Order::Bgr,
        _ => Order::Rgb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begin() -> Setup {
        let mut s = Setup::new(&Settings::default());
        s.step = Step::Lights;
        s.begin_check();
        s
    }

    #[test]
    fn finds_the_colour_order() {
        // What a strip shows for (red, green) under each wiring, worked out from the bytes sent.
        for (truth, letters) in [("rgb", "rg"), ("grb", "gr"), ("gbr", "gb"), ("brg", "br"), ("bgr", "bg")] {
            let base = |c| Base::ALL["rgb".find(c).unwrap()];
            let mut s = begin();
            let (a, b) = (base(letters.as_bytes()[0] as char), base(letters.as_bytes()[1] as char));
            if a == Base::Red {
                s.answer(Answer::Expected);
            } else {
                s.answer(Answer::Another);
                s.answer(Answer::Other(a));
                assert_eq!(s.pattern().unwrap()[0], [0, 255, 0]);
                s.answer(Answer::Other(b));
            }
            assert_eq!(s.check, Check::Confirmed);
            assert_eq!(serde_json::to_value(s.draft.config.device.order).unwrap(), truth);
        }
    }

    #[test]
    fn tries_every_speed_then_gives_up() {
        let mut s = begin();
        s.answer(Answer::Nothing);
        assert_eq!(s.check, Check::Power);
        s.answer(Answer::PowerIsOn);
        let mut seen = vec![s.draft.config.device.speed];
        loop {
            s.answer(Answer::Nothing);
            if s.check == Check::GaveUp {
                break;
            }
            seen.push(s.draft.config.device.speed);
        }
        assert_eq!(seen, SPEEDS);
        s.answer(Answer::Again);
        assert_eq!((s.check, s.draft.config.device.speed), (Check::Red, SPEEDS[0]));
    }

    #[test]
    fn corners_become_a_layout() {
        let mut s = begin();
        assert_eq!(s.marks, [21, 57, 78, 0, 113]);
        assert!(s.apply_marks());
        assert_eq!(s.draft.config.layout, Layout::default());
        s.marks = [20, 50, 70, 0, 99];
        assert!(s.apply_marks());
        let l = &s.draft.config.layout;
        assert_eq!((l.left, l.top, l.right, l.bottom), (20, 30, 20, 30));
        s.set_total(50);
        assert!(!s.apply_marks() && s.problem.is_some());
    }
}
