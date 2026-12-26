use super::{Controller, Display, Recording};
use backlight_engine::config::Config;
use backlight_engine::engine::Engine;
use backlight_engine::sample::Frame;
use std::path::PathBuf;
use std::sync::Arc;

pub fn displays() -> Vec<Display> {
    vec![Display { id: "stub".into(), name: "Example Display".into(), device: "stub".into(), aspect: 16.0 / 9.0 }]
}
pub fn controllers() -> Vec<Controller> {
    let port = std::env::var("BACKLIGHT_FAKE_PORT").ok();
    port.map(|port| Controller { id: "simulated".into(), port }).into_iter().collect()
}
pub fn driver_missing() -> bool {
    false
}
/// A pseudo-terminal has no speed.
pub fn adapt(mut c: Config) -> Config {
    c.device.speed = 0;
    c
}
pub fn awake() -> bool {
    true
}
pub fn watch(_: Arc<Engine>, _: fn(bool)) {}
pub fn is_first() -> bool {
    true
}
pub fn starts_at_login() -> bool {
    false
}
pub fn set_starts_at_login(_: bool) -> bool {
    false
}
pub fn data_folder() -> PathBuf {
    std::env::temp_dir().join("backlight-windows-preview")
}
pub fn fetch(_: &str) -> Option<String> {
    None
}
pub fn open(_: &str) {}

pub struct Recorder;
impl Recorder {
    pub fn start(r: Recording, engine: Arc<Engine>) -> Self {
        if let Recording::Picture { .. } = r {
            let (w, h) = (160, 90);
            let data: Vec<u8> = (0..w * h)
                .flat_map(|i| [(255 - i % w) as u8, (i / w * 2) as u8, (i % w + 60) as u8, 255])
                .collect();
            engine.push_frame(&Frame { data: &data, width: w, height: h, stride: w * 4 });
        }
        Self
    }
    pub fn failed(&self) -> bool {
        false
    }
}
pub fn bring_forward() {}
pub fn show_other() {}
pub fn quit_other() {}
