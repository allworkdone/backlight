//! Settings shared with the app as one JSON document.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Rgb = [u8; 3];

#[derive(Debug, PartialEq)]
pub enum ConfigError {
    Json(String),
    Range(&'static str),
}

/// A screen region, as fractions of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub hmin: f32,
    pub hmax: f32,
    pub vmin: f32,
    pub vmax: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    Rgb,
    Rbg,
    Grb,
    Gbr,
    Brg,
    Bgr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub total: u16,
    pub speed: u32,
    pub order: Order,
    pub rewrite_ms: u32,
    pub latch_ms: u32,
}
impl Default for Device {
    fn default() -> Self {
        Self { total: 150, speed: 1_000_000, order: Order::Rgb, rewrite_ms: 1000, latch_ms: 30 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Corners {
    pub tl: [f32; 2],
    pub tr: [f32; 2],
    pub br: [f32; 2],
    pub bl: [f32; 2],
}
impl Default for Corners {
    fn default() -> Self {
        Self { tl: [0.0, 0.0], tr: [1.0, 0.0], br: [1.0, 1.0], bl: [0.0, 1.0] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
    pub gap_len: u16,
    pub gap_pos: u16,
    pub position: u16,
    pub reverse: bool,
    pub hdepth: f32,
    pub vdepth: f32,
    pub overlap: f32,
    pub edge_gap: f32,
    pub corners: Corners,
    pub off: Vec<u16>,
    pub overrides: BTreeMap<u16, Rect>,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            top: 36,
            bottom: 36,
            left: 21,
            right: 21,
            gap_len: 0,
            gap_pos: 0,
            position: 93,
            reverse: false,
            hdepth: 0.08,
            vdepth: 0.05,
            overlap: 0.0,
            edge_gap: 0.0,
            corners: Corners::default(),
            off: vec![],
            overrides: BTreeMap::new(),
        }
    }
}
impl Layout {
    /// LEDs on the four edges, before the gap is removed.
    pub fn slots(&self) -> usize {
        [self.top, self.right, self.bottom, self.left].iter().map(|&n| n as usize).sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mapping {
    Mean,
    Squared,
    Dominant,
    Screen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Color {
    pub mapping: Mapping,
    pub brightness: u8,
    pub compensation: u8,
    pub gamma: [f32; 3],
    pub saturation_gain: f32,
    pub brightness_gain: f32,
    pub red: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub cyan: Rgb,
    pub magenta: Rgb,
    pub yellow: Rgb,
    pub white: Rgb,
    pub backlight_threshold: u8,
    pub backlight_colored: bool,
    /// Of white, in kelvin. 6600 leaves colours as they are.
    pub temperature: u32,
    /// A dark light comes on at this level, and goes out below `turn_off`. Keeps it from flickering.
    pub turn_on: u8,
    pub turn_off: u8,
}
impl Default for Color {
    fn default() -> Self {
        Self {
            mapping: Mapping::Mean,
            brightness: 100,
            compensation: 100,
            gamma: [2.2; 3],
            saturation_gain: 1.0,
            brightness_gain: 1.0,
            red: [255, 0, 0],
            green: [0, 255, 0],
            blue: [0, 0, 255],
            cyan: [0, 255, 255],
            magenta: [255, 0, 255],
            yellow: [255, 255, 0],
            white: [255, 255, 255],
            backlight_threshold: 0,
            backlight_colored: false,
            temperature: 6600,
            turn_on: 0,
            turn_off: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SmoothKind {
    Linear,
    Decay,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Smoothing {
    pub enabled: bool,
    pub kind: SmoothKind,
    pub time_ms: u32,
    pub hz: u32,
    pub decay: f32,
    pub delay_ms: u32,
}
impl Default for Smoothing {
    fn default() -> Self {
        Self { enabled: true, kind: SmoothKind::Linear, time_ms: 150, hz: 25, decay: 1.0, delay_ms: 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarMode {
    Default,
    Classic,
    Osd,
    Letterbox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bars {
    pub enabled: bool,
    pub threshold: f32,
    pub mode: BarMode,
    pub hold_frames: u32,
    pub max_inconsistent: u32,
    pub blur: u32,
    /// Leaves lights where they are along their own edge.
    pub keep_axis: bool,
}
impl Default for Bars {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold: 0.05,
            mode: BarMode::Default,
            hold_frames: 50,
            max_inconsistent: 10,
            blur: 1,
            keep_axis: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crop {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capture {
    pub fps: u32,
    pub width: u32,
    pub crop: Crop,
}
impl Default for Capture {
    fn default() -> Self {
        Self { fps: 25, width: 320, crop: Crop::default() }
    }
}

macro_rules! effects {
    ($($name:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum EffectKind { $($name),* }
        impl EffectKind {
            pub const ALL: &[EffectKind] = &[$(EffectKind::$name),*];
        }
    };
}
effects! {
    RainbowSwirl, RainbowSwirlFast, RainbowMood, DoubleSwirl, AtomicSwirl, Waves,
    SeaWaves, Plasma, WarmBlobs, ColdBlobs, FullColorBlobs, BlueBlobs,
    GreenBlobs, RedBlobs, Candle, Fire, Lights, Random,
    Breath, CinemaBrighten, CinemaDim, KnightRider, Snake, Trails,
    TrailsColor, Matrix, Traces, Sparks, Collision, PacMan, Juggler,
    XMas, PoliceSolid, PoliceSingle, StrobeRed, StrobeWhite, NotifyBlue,
    LightClock, Flags, Shutdown, LedTest, LedTestSequence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    pub kind: EffectKind,
    pub speed: f32,
    /// Replaces the effect's own colour, for effects that have one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}
impl Default for Effect {
    fn default() -> Self {
        Self { kind: EffectKind::RainbowSwirl, speed: 1.0, color: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicStyle {
    Spectrum,
    Pulse,
    Level,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Music {
    pub style: MusicStyle,
    pub sensitivity: f32,
    /// Replaces the style's own colours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}
impl Default for Music {
    fn default() -> Self {
        Self { style: MusicStyle::Spectrum, sensitivity: 1.0, color: None }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub device: Device,
    pub layout: Layout,
    pub color: Color,
    pub smoothing: Smoothing,
    pub bars: Bars,
    pub capture: Capture,
    pub effect: Effect,
    pub music: Music,
}

fn check(ok: bool, what: &'static str) -> Result<(), ConfigError> {
    if ok { Ok(()) } else { Err(ConfigError::Range(what)) }
}

impl Layout {
    pub fn validate(&self) -> Result<(), ConfigError> {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        let slots = self.slots();
        check((1..=2000).contains(&slots), "led count")?;
        check((self.gap_len as usize) < slots, "gap length")?;
        check((self.gap_pos as usize + self.gap_len as usize) <= slots, "gap position")?;
        check(unit(self.hdepth) && unit(self.vdepth) && unit(self.overlap), "depth or overlap")?;
        check((0.0..=0.5).contains(&self.edge_gap), "edge gap")?;
        let c = &self.corners;
        check([c.tl, c.tr, c.br, c.bl].iter().flatten().all(|&v| unit(v)), "corners")?;
        check(
            self.overrides.values().all(|r| {
                unit(r.hmin) && unit(r.hmax) && unit(r.vmin) && unit(r.vmax) && r.hmin < r.hmax && r.vmin < r.vmax
            }),
            "light position",
        )
    }
}

impl Config {
    pub fn parse(json: &str) -> Result<Config, ConfigError> {
        let c: Config = serde_json::from_str(json).map_err(|e| ConfigError::Json(e.to_string()))?;
        c.validate()?;
        Ok(c)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let d = &self.device;
        check((1..=2000).contains(&d.total), "total")?;
        check(d.speed == 0 || (9600..=4_000_000).contains(&d.speed), "speed")?;
        check((100..=10_000).contains(&d.rewrite_ms) && d.latch_ms <= 1000, "timing")?;
        self.layout.validate()?;
        check(self.layout.slots() - self.layout.gap_len as usize <= d.total as usize, "led count above total")?;
        let c = &self.color;
        check(c.brightness <= 100 && c.compensation <= 100 && c.backlight_threshold <= 100, "brightness")?;
        check(c.gamma.iter().all(|g| (0.1..=5.0).contains(g)), "gamma")?;
        check([c.saturation_gain, c.brightness_gain].iter().all(|g| (0.0..=10.0).contains(g)), "gain")?;
        check((1000..=40_000).contains(&c.temperature), "temperature")?;
        let s = &self.smoothing;
        check((1..=5000).contains(&s.time_ms) && (1..=200).contains(&s.hz), "smoothing")?;
        check((1.0..=20.0).contains(&s.decay) && s.delay_ms <= 2048, "smoothing")?;
        check((0.0..=1.0).contains(&self.bars.threshold), "bar threshold")?;
        check((0.1..=5.0).contains(&self.effect.speed), "effect speed")?;
        check((0.2..=3.0).contains(&self.music.sensitivity), "music sensitivity")?;
        let p = &self.capture;
        check((1..=60).contains(&p.fps) && (64..=1280).contains(&p.width), "capture")?;
        let k = &p.crop;
        check([k.left, k.right, k.top, k.bottom].iter().all(|v| (0.0..=0.45).contains(v)), "crop")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        assert_eq!(Config::parse("{}").unwrap(), Config::default());
        let json = serde_json::to_string(&Config::default()).unwrap();
        assert_eq!(Config::parse(&json).unwrap(), Config::default());
    }

    #[test]
    fn rejects_bad_values() {
        for bad in [
            r#"{"device":{"total":0}}"#,
            r#"{"device":{"total":100}}"#,
            r#"{"device":{"order":"rrr"}}"#,
            r#"{"layout":{"overrides":{"3":{"hmin":0.5,"hmax":0.5,"vmin":0,"vmax":1}}}}"#,
            r#"{"layout":{"overrides":{"3":{"hmin":0.5,"hmax":1.5,"vmin":0,"vmax":1}}}}"#,
            r#"{"layout":{"top":0,"bottom":0,"left":0,"right":0}}"#,
            r#"{"color":{"gamma":[0,2,2]}}"#,
            r#"{"color":{"gamma":[2,2]}}"#,
            r#"{"color":{"temperature":500}}"#,
            r#"{"effect":{"speed":0}}"#,
            r#"{"effect":{"kind":"disco"}}"#,
            r#"{"music":{"sensitivity":0}}"#,
            r#"{"music":{"style":"disco"}}"#,
            "nonsense",
        ] {
            assert!(Config::parse(bad).is_err(), "{bad}");
        }
        let mut c = Config::default();
        c.color.gamma[0] = f32::NAN;
        assert!(c.validate().is_err());
    }
}
