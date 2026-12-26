//! What the app tells the user about its lights.
use crate::settings::Source;
use backlight_engine::engine::Status;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    NeedsSetup,
    Off,
    NotConnected,
    DriverMissing,
    PortBusy,
    Failed,
    /// Waiting for a display or a recording that is expected any moment.
    Starting,
    DisplayMissing,
    CaptureFailed,
    Running,
}

pub struct Inputs {
    pub setup_done: bool,
    pub is_on: bool,
    pub source: Source,
    pub has_controller: bool,
    pub driver_missing: bool,
    pub engine: Status,
    pub has_display: bool,
    pub capture_failed: bool,
    /// Whether trouble has lasted long enough to report.
    pub settled: bool,
}

impl State {
    pub fn resolve(i: &Inputs) -> State {
        let screen = i.source == Source::Screen;
        let records = screen || i.source == Source::Music;
        match i {
            _ if !i.setup_done => State::NeedsSetup,
            _ if !i.is_on => State::Off,
            _ if !i.has_controller && i.driver_missing => State::DriverMissing,
            _ if !i.has_controller => State::NotConnected,
            _ if i.engine == Status::Busy => State::PortBusy,
            _ if i.engine == Status::Error => State::Failed,
            _ if !i.settled && ((screen && !i.has_display) || (records && i.capture_failed)) => State::Starting,
            _ if screen && !i.has_display => State::DisplayMissing,
            _ if records && i.capture_failed => State::CaptureFailed,
            _ => State::Running,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            State::NeedsSetup => "Not set up yet",
            State::Off => "Off",
            State::NotConnected => "Lights not connected",
            State::DriverMissing => "The controller needs a driver",
            State::PortBusy => "Another app is using the lights",
            State::Failed => "The lights are not responding",
            State::Starting => "Starting…",
            State::DisplayMissing => "Display not connected",
            State::CaptureFailed => "Recording stopped",
            State::Running => "Connected",
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            State::NotConnected => "Plug the controller’s USB cable into this PC.",
            State::DriverMissing => "Windows sees the controller but cannot use it yet. Install the CH340 driver.",
            State::PortBusy => "Quit the other app, such as Hyperion, and Backlight will connect.",
            State::Failed => "Unplug the USB cable and plug it back in.",
            State::DisplayMissing => {
                "The lights come back when the display does. If they are behind another display now, choose it."
            }
            State::CaptureFailed => "Trying again. If this stays, restart Backlight.",
            _ => "",
        }
    }
}

/// Tells trouble that lasts from the few seconds Windows needs after a display is connected or woken.
#[derive(Default)]
pub struct Trouble(Option<Instant>);
impl Trouble {
    pub fn has_lasted(&mut self, present: bool, now: Instant) -> bool {
        if !present {
            self.0 = None;
            return false;
        }
        now - *self.0.get_or_insert(now) >= Duration::from_secs(5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Inputs {
        Inputs {
            setup_done: true,
            is_on: true,
            source: Source::Screen,
            has_controller: true,
            driver_missing: false,
            engine: Status::Connected,
            has_display: true,
            capture_failed: false,
            settled: true,
        }
    }

    #[test]
    fn the_first_problem_wins() {
        let s = |f: fn(&mut Inputs)| {
            let mut i = inputs();
            f(&mut i);
            State::resolve(&i)
        };
        assert_eq!(s(|_| ()), State::Running);
        assert_eq!(s(|i| (i.is_on, i.has_controller) = (false, false)), State::Off);
        assert_eq!(s(|i| (i.has_controller, i.driver_missing) = (false, true)), State::DriverMissing);
        assert_eq!(s(|i| i.engine = Status::Busy), State::PortBusy);
        assert_eq!(s(|i| i.has_display = false), State::DisplayMissing);
        assert_eq!(s(|i| (i.has_display, i.settled) = (false, false)), State::Starting);
        assert_eq!(s(|i| (i.has_display, i.source) = (false, Source::Music)), State::Running);
        assert_eq!(s(|i| (i.capture_failed, i.source) = (true, Source::Music)), State::CaptureFailed);
        assert_eq!(s(|i| (i.capture_failed, i.source) = (true, Source::Effect)), State::Running);
    }

    #[test]
    fn trouble_is_reported_once_it_lasts() {
        let (mut t, start) = (Trouble::default(), Instant::now());
        let steps = [(true, 0), (true, 4), (true, 6), (false, 7), (true, 8), (true, 12), (true, 13)];
        let lasted = steps.map(|(p, s)| t.has_lasted(p, start + Duration::from_secs(s)));
        assert_eq!(lasted, [false, false, true, false, false, false, true]);
    }
}
