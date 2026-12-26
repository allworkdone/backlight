//! Everything that depends on the operating system. The stub only exists to draw
//! the interface and run tests on other systems; it never touches real hardware.
use backlight_engine::config::Capture;

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// Stays the same across restarts and reconnects.
    pub id: String,
    pub name: String,
    /// What Windows calls it right now, such as \\.\DISPLAY1.
    pub device: String,
    pub aspect: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Controller {
    pub id: String,
    pub port: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Recording {
    Picture(Display, Capture),
    /// Whatever the PC plays.
    Sound,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
