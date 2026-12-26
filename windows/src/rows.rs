//! What each page offers, and what each control changes.
use crate::Kind;
use crate::app::App;
use crate::effects;
use crate::settings::{Settings, Source};
use crate::setup::{Answer, Base, Check, Setup, Step};
use crate::state::State;
use crate::update::{self, Found};
use backlight_engine::config::*;
use backlight_engine::engine::Status;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Layout,
    Colour,
    Capture,
    Device,
    General,
}
impl Page {
    pub const ALL: [Page; 6] = [Page::Home, Page::Layout, Page::Colour, Page::Capture, Page::Device, Page::General];
}

/// What is shown. Compared to find out what has to be drawn again.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub value: f32,
    pub range: (f32, f32, f32),
    pub options: Vec<String>,
    pub color: Rgb,
    pub calibrates: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    StartAtLogin,
    Setup,
    CheckForUpdates,
    Open(&'static str),
    Report,
}

pub enum Act {
    Nothing,
    Set(Box<dyn Fn(&mut Settings, f32)>),
    SetColor(Box<dyn Fn(&mut Settings, Rgb)>),
    Wizard(Box<dyn Fn(&mut Setup, f32)>),
    Do(Command),
}

pub struct Item {
    pub line: Line,
    pub act: Act,
}
impl Item {
    fn new(kind: Kind, title: &str, act: Act) -> Self {
        let line = Line {
            kind,
            title: title.into(),
            text: String::new(),
            value: 0.0,
            range: (0.0, 1.0, 1.0),
            options: vec![],
            color: [0; 3],
            calibrates: false,
            enabled: true,
        };
        Self { line, act }
    }
    fn when(mut self, enabled: bool) -> Self {
        self.line.enabled = enabled;
        self
    }
}

fn header(title: &str) -> Item {
    Item::new(Kind::Header, title, Act::Nothing)
}
fn text(kind: Kind, title: &str, text: impl Into<String>) -> Item {
    let mut i = Item::new(kind, title, Act::Nothing);
    i.line.text = text.into();
    i
}
fn note(t: impl Into<String>) -> Item {
    text(Kind::Note, "", t)
}
fn warning(t: impl Into<String>) -> Item {
    text(Kind::Warning, "", t)
}
fn choose(kind: Kind, title: &str, options: Vec<String>, current: Option<usize>, act: Act) -> Item {
    let mut i = Item::new(kind, title, act);
    i.line.options = options;
    i.line.value = current.map_or(-1.0, |c| c as f32);
    i
}
fn button(title: &str, label: &str, command: Command) -> Item {
    choose(Kind::Buttons, title, vec![label.into()], None, Act::Do(command))
}
fn restore(set: fn(&mut Settings)) -> Item {
    let act = Act::Set(Box::new(move |s, _| set(s)));
    let mut i = choose(Kind::Buttons, "", vec!["Restore Defaults".into()], None, act);
    i.line.calibrates = true; // Sits at the end of the line.
    i
}

macro_rules! toggle {
    ($s:ident, $title:expr, $($path:tt)+) => {{
        let mut i = Item::new(Kind::Toggle, $title, Act::Set(Box::new(|s, v| s.$($path)+ = v > 0.0)));
        i.line.value = $s.$($path)+ as u8 as f32;
        i
    }};
}
/// A slider. Rounds here, so a value always is one the slider can show.
macro_rules! slider {
    ($s:ident, $title:expr, $($path:ident).+ $([$n:expr])?, $min:expr, $max:expr, $step:expr, $show:expr) => {{
        let set = move |s: &mut Settings, v: f32| {
            let v = (f64::from(v) / $step as f64).round() * $step as f64;
            s.$($path).+ $([$n])? = v.clamp($min as f64, $max as f64) as _;
        };
        let mut i = Item::new(Kind::Slider, $title, Act::Set(Box::new(set)));
        let v = $s.$($path).+ $([$n])? as f32;
        i.line.value = v;
        i.line.range = ($min as f32, $max as f32, $step as f32);
        i.line.text = $show(v);
        i
    }};
}
macro_rules! number {
    ($s:ident, $title:expr, $($path:ident).+, $min:expr, $max:expr) => {{
        let max = $max;
        let set = move |s: &mut Settings, v: f32| s.$($path).+ = v.clamp($min as f32, max as f32) as _;
        let mut i = Item::new(Kind::Number, $title, Act::Set(Box::new(set)));
        i.line.value = $s.$($path).+ as f32;
        i.line.range = ($min as f32, max as f32, 1.0);
        i
    }};
}
macro_rules! choice {
    ($s:ident, $kind:expr, $title:expr, $($path:ident).+, $options:expr) => {{
        let all: Vec<_> = $options.into_iter().collect();
        let current = all.iter().position(|o| o.0 == $s.$($path).+);
        let names = all.iter().map(|o| String::from(o.1.clone())).collect();
        let set = move |s: &mut Settings, v: f32| {
            if let Some(o) = all.get(v as usize) {
                s.$($path).+ = o.0.clone();
            }
        };
        choose($kind, $title, names, current, Act::Set(Box::new(set)))
    }};
}

fn plain(v: f32) -> String {
    format!("{v:.0}")
}
fn percent(v: f32) -> String {
    let p = (v * 1000.0).round() / 10.0;
    format!("{p}%")
}
fn thousands(n: u32) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", thousands(n / 1000), n % 1000) }
}
fn hundredths(v: f32) -> String {
    format!("{v:.0}%")
}
fn ms(v: f32) -> String {
    format!("{v:.0} ms")
}
fn times(v: f32) -> String {
    format!("{v:.1}×")
}

fn color(title: &str, current: Rgb, set: impl Fn(&mut Settings, Rgb) + 'static) -> Item {
    let mut i = Item::new(Kind::Colour, title, Act::SetColor(Box::new(set)));
    i.line.color = current;
    i.line.calibrates = !title.is_empty();
    i
}

pub fn page(page: Page, app: &App) -> Vec<Item> {
    let s = &app.settings;
    match page {
        Page::Home => home(app),
        Page::Layout => layout(s),
        Page::Colour => colour(s),
        Page::Capture => capture(s),
        Page::Device => device(app),
        Page::General => general(app),
    }
}

fn displays(app: &App) -> Vec<(Option<String>, String)> {
    app.displays.iter().map(|d| (Some(d.id.clone()), d.name.clone())).collect()
}

fn home(app: &App) -> Vec<Item> {
    let s = &app.settings;
    if !s.setup_done {
        return vec![button("Backlight has to find your lights first", "Set Up", Command::Setup)];
    }
    let mut v = vec![];
    match app.state {
        State::DisplayMissing => {
            for d in &app.displays {
                let id = d.id.clone();
                let act = Act::Set(Box::new(move |s, _| s.display = Some(id.clone())));
                v.push(choose(Kind::Buttons, &d.name, vec!["Use This Display".into()], None, act));
            }
        }
        State::DriverMissing => v.push(driver()),
        _ => (),
    }
    v.extend(offer(app).into_iter().filter(|_| matches!(app.update.found, Found::Version(_))));
    v.push(toggle!(s, "Lights", is_on));
    if !s.is_on {
        return v;
    }
    let sources =
        [(Source::Screen, "Screen"), (Source::Color, "Colour"), (Source::Effect, "Effect"), (Source::Music, "Music")];
    v.push(choice!(s, Kind::Segments, "", source, sources));
    match s.source {
        Source::Screen => (),
        Source::Color => v.push(color("", s.fixed_color, |s, c| s.fixed_color = c)),
        Source::Effect => effect(s, &mut v),
        Source::Music => music(s, &mut v),
    }
    v.push(slider!(s, "Brightness", config.color.brightness, 0, 100, 1, hundredths));
    v
}

fn effect(s: &Settings, v: &mut Vec<Item>) {
    let kind = s.config.effect.kind;
    let names = effects::LIST.iter().map(|e| e.1.into()).collect();
    let current = effects::LIST.iter().position(|e| e.0 == kind);
    // A colour chosen for one effect rarely suits the next.
    let set = |s: &mut Settings, v: f32| {
        if let Some(e) = effects::LIST.get(v as usize) {
            (s.config.effect.kind, s.config.effect.color) = (e.0, None);
        }
    };
    v.push(choose(Kind::Choice, "Effect", names, current, Act::Set(Box::new(set))));
    v.push(slider!(s, "Speed", config.effect.speed, 0.1, 5, 0.1, times));
    if let Some(own) = effects::default_color(kind) {
        v.push(color("", s.config.effect.color.unwrap_or(own), |s, c| s.config.effect.color = Some(c)));
        let act = Act::Set(Box::new(|s, _| s.config.effect.color = None));
        let changed = s.config.effect.color.is_some();
        v.push(choose(Kind::Buttons, "Colour of the effect", vec!["Reset".into()], None, act).when(changed));
    }
    if effects::flashes(kind) {
        v.push(warning("This effect flashes. Avoid it around anyone sensitive to flashing lights."));
    }
}

fn music(s: &Settings, v: &mut Vec<Item>) {
    let styles = [(MusicStyle::Spectrum, "Spectrum"), (MusicStyle::Pulse, "Pulse"), (MusicStyle::Level, "Level")];
    v.push(choice!(s, Kind::Choice, "Style", config.music.style, styles));
    v.push(slider!(s, "Sensitivity", config.music.sensitivity, 0.2, 3, 0.1, times));
    let set = |s: &mut Settings, v: f32| s.config.music.color = (v > 0.0).then_some([0, 120, 255]);
    let mut one = Item::new(Kind::Toggle, "Use one colour", Act::Set(Box::new(set)));
    one.line.value = s.config.music.color.is_some() as u8 as f32;
    v.push(one);
    if let Some(c) = s.config.music.color {
        v.push(color("", c, |s, c| s.config.music.color = Some(c)));
    }
    v.push(note("Follows the sound playing on this PC. The lights go dark when it is quiet."));
    if s.config.music.style == MusicStyle::Pulse {
        v.push(warning("This style flashes. Avoid it around anyone sensitive to flashing lights."));
    }
}

fn layout(s: &Settings) -> Vec<Item> {
    let l = &s.config.layout;
    let last = (l.slots() - l.gap_len as usize).saturating_sub(1);
    vec![
        header("Lights on each side"),
        number!(s, "Top", config.layout.top, 0, 1000),
        number!(s, "Right", config.layout.right, 0, 1000),
        number!(s, "Bottom", config.layout.bottom, 0, 1000),
        number!(s, "Left", config.layout.left, 0, 1000),
        header("Wiring"),
        number!(s, "First light", config.layout.position, 0, last),
        toggle!(s, "Runs the other way", config.layout.reverse),
        number!(s, "Missing lights in a gap", config.layout.gap_len, 0, 500),
        number!(s, "Gap starts at", config.layout.gap_pos, 0, 2000),
        header("Area each light looks at"),
        slider!(s, "Depth at top and bottom", config.layout.hdepth, 0.01, 0.5, 0.005, percent),
        slider!(s, "Depth at the sides", config.layout.vdepth, 0.01, 0.5, 0.005, percent),
        slider!(s, "Overlap with neighbours", config.layout.overlap, 0, 0.25, 0.005, percent),
        slider!(s, "Space at the corners", config.layout.edge_gap, 0, 0.5, 0.005, percent),
        header("Corner points"),
        slider!(s, "Top left, across", config.layout.corners.tl[0], 0, 1, 0.005, percent),
        slider!(s, "Top left, down", config.layout.corners.tl[1], 0, 1, 0.005, percent),
        slider!(s, "Top right, across", config.layout.corners.tr[0], 0, 1, 0.005, percent),
        slider!(s, "Top right, down", config.layout.corners.tr[1], 0, 1, 0.005, percent),
        slider!(s, "Bottom right, across", config.layout.corners.br[0], 0, 1, 0.005, percent),
        slider!(s, "Bottom right, down", config.layout.corners.br[1], 0, 1, 0.005, percent),
        slider!(s, "Bottom left, across", config.layout.corners.bl[0], 0, 1, 0.005, percent),
        slider!(s, "Bottom left, down", config.layout.corners.bl[1], 0, 1, 0.005, percent),
        restore(|s| s.config.layout = Layout::default()),
    ]
}

fn colour(s: &Settings) -> Vec<Item> {
    let c = &s.config.color;
    let smooth = &s.config.smoothing;
    let mappings = [
        (Mapping::Mean, "Average"),
        (Mapping::Squared, "Bright average"),
        (Mapping::Dominant, "Most common colour"),
        (Mapping::Screen, "Same for all lights"),
    ];
    let kelvin = |v: f32| format!("{v:.0} K");
    let gamma = |v: f32| format!("{v:.2}");
    let on_at = |v: f32| if v == 0.0 { "Off".into() } else { plain(v) };
    let mut v = vec![
        header("Picture"),
        choice!(s, Kind::Choice, "Colour of each light", config.color.mapping, mappings),
        slider!(s, "Saturation", config.color.saturation_gain, 0, 3, 0.05, percent),
        slider!(s, "Picture brightness", config.color.brightness_gain, 0, 3, 0.05, percent),
        header("Brightness"),
        slider!(s, "Brightness", config.color.brightness, 0, 100, 1, hundredths),
        slider!(s, "Dim white and mixed colours", config.color.compensation, 0, 100, 1, hundredths),
        slider!(s, "Minimum glow", config.color.backlight_threshold, 0, 100, 1, hundredths),
        slider!(s, "Dark lights come on at", config.color.turn_on, 0, 64, 1, on_at),
        slider!(s, "And go out below", config.color.turn_off, 0, 64, 1, plain).when(c.turn_on > 0),
        toggle!(s, "Keep the colour in the glow", config.color.backlight_colored).when(c.backlight_threshold > 0),
        note(
            "White uses all three colours at once, so it looks brighter and draws more power unless it is dimmed. \
             If lights flicker in dark scenes, raise the level they come on at.",
        ),
        header("Gamma and white"),
        slider!(s, "White", config.color.temperature, 2000, 12_000, 100, kelvin),
        slider!(s, "Red", config.color.gamma[0], 0.5, 4, 0.05, gamma),
        slider!(s, "Green", config.color.gamma[1], 0.5, 4, 0.05, gamma),
        slider!(s, "Blue", config.color.gamma[2], 0.5, 4, 0.05, gamma),
        header("Calibration"),
        color("Red", c.red, |s, c| s.config.color.red = c),
        color("Green", c.green, |s, c| s.config.color.green = c),
        color("Blue", c.blue, |s, c| s.config.color.blue = c),
        color("Cyan", c.cyan, |s, c| s.config.color.cyan = c),
        color("Magenta", c.magenta, |s, c| s.config.color.magenta = c),
        color("Yellow", c.yellow, |s, c| s.config.color.yellow = c),
        color("White", c.white, |s, c| s.config.color.white = c),
        note("What the strip shows for each pure colour. Change these if, for example, white looks blue."),
        header("Smoothing"),
        toggle!(s, "Smooth colour changes", config.smoothing.enabled),
        choice!(
            s,
            Kind::Choice,
            "Style",
            config.smoothing.kind,
            [(SmoothKind::Linear, "Even"), (SmoothKind::Decay, "Fading")]
        )
        .when(smooth.enabled),
        slider!(s, "Duration", config.smoothing.time_ms, 10, 2000, 10, ms).when(smooth.enabled),
    ];
    if smooth.kind == SmoothKind::Decay {
        let show = |v: f32| format!("{v:.1}");
        v.push(
            slider!(s, "Favour newer colours", config.smoothing.decay, 1, 20, 0.5, show).when(smooth.enabled),
        );
    }
    v.push(slider!(s, "Updates per second", config.smoothing.hz, 1, 100, 1, plain));
    v.push(slider!(s, "Delay", config.smoothing.delay_ms, 0, 2000, 10, ms));
    v.push(restore(|s| {
        (s.config.color, s.config.smoothing) = (Color::default(), Smoothing::default());
    }));
    v
}

fn capture(s: &Settings) -> Vec<Item> {
    let on = s.config.bars.enabled;
    let modes = [
        (BarMode::Default, "Bars on any side"),
        (BarMode::Letterbox, "Bars above and below only"),
        (BarMode::Osd, "Bars, ignoring on-screen menus"),
        (BarMode::Classic, "From the top left corner"),
    ];
    let details = [(160, "Low"), (320, "Normal"), (640, "High"), (1280, "Highest")];
    vec![
        header("Screen"),
        slider!(s, "Pictures per second", config.capture.fps, 1, 60, 1, plain),
        choice!(s, Kind::Choice, "Detail", config.capture.width, details),
        note("Higher values react faster and more precisely, and use more power."),
        header("Ignore the edges"),
        slider!(s, "Left", config.capture.crop.left, 0, 0.45, 0.005, percent),
        slider!(s, "Right", config.capture.crop.right, 0, 0.45, 0.005, percent),
        slider!(s, "Top", config.capture.crop.top, 0, 0.45, 0.005, percent),
        slider!(s, "Bottom", config.capture.crop.bottom, 0, 0.45, 0.005, percent),
        header("Black bars"),
        toggle!(s, "Skip black bars around films", config.bars.enabled),
        choice!(s, Kind::Choice, "Look for", config.bars.mode, modes).when(on),
        slider!(s, "Counts as black up to", config.bars.threshold, 0, 0.5, 0.01, percent).when(on),
        number!(s, "Updates before bars are skipped", config.bars.hold_frames, 1, 1000).when(on),
        number!(s, "Odd updates to ignore", config.bars.max_inconsistent, 0, 100).when(on),
        number!(s, "Extra pixels to skip", config.bars.blur, 0, 20).when(on),
        toggle!(s, "Keep lights in place along their edge", config.bars.keep_axis).when(on),
        restore(|s| (s.config.capture, s.config.bars) = (Capture::default(), Bars::default())),
    ]
}

fn driver() -> Item {
    let page = "https://www.wch-ic.com/downloads/CH341SER_EXE.html";
    button("The controller needs its maker’s CH340 driver", "Open Download Page", Command::Open(page))
}

fn device(app: &App) -> Vec<Item> {
    let s = &app.settings;
    let mut speeds = vec![115_200, 230_400, 460_800, 500_000, 921_600, 1_000_000, 1_500_000, 2_000_000];
    speeds.push(s.config.device.speed);
    speeds.sort();
    speeds.dedup();
    let speeds = speeds.into_iter().map(|n| (n, format!("{} baud", thousands(n))));
    let orders = [
        (Order::Rgb, "RGB"),
        (Order::Rbg, "RBG"),
        (Order::Grb, "GRB"),
        (Order::Gbr, "GBR"),
        (Order::Brg, "BRG"),
        (Order::Bgr, "BGR"),
    ];
    let mut v = vec![header("Connection")];
    if app.controllers.len() > 1 {
        v.push(choice!(s, Kind::Choice, "Controller", controller, controllers(app)));
    }
    if app.driver_missing {
        v.push(driver());
    }
    let port = app.controller(s).map_or("Not connected", |c| &c.port);
    v.extend([
        text(Kind::Value, "Port", port),
        choice!(s, Kind::Choice, "Speed", config.device.speed, speeds),
        note("Setup finds these for you. A wrong speed leaves the strip dark."),
        header("Strip"),
        number!(s, "Lights on the strip", config.device.total, 1, 2000),
        choice!(s, Kind::Choice, "Colour order", config.device.order, orders),
        header("Timing"),
        slider!(s, "Repeat at least every", config.device.rewrite_ms, 100, 10_000, 100, ms),
        slider!(s, "Wait between updates", config.device.latch_ms, 0, 200, 5, ms),
        restore(|s| s.config.device = Device::default()),
    ]);
    v
}

fn controllers(app: &App) -> Vec<(Option<String>, String)> {
    app.controllers.iter().map(|c| (Some(c.id.clone()), format!("Controller on {}", c.port))).collect()
}

fn offer(app: &App) -> Option<Item> {
    let page = Command::Open(update::PAGE);
    Some(match &app.update.found {
        Found::Nothing => return None,
        Found::Checking => note("Checking for updates…"),
        Found::UpToDate => note("Backlight is up to date."),
        Found::Version(v) => button(&format!("Version {v} is available"), "Open Download Page", page),
        Found::Failed => button("GitHub could not be reached", "Open Download Page", page),
    })
}

fn general(app: &App) -> Vec<Item> {
    let s = &app.settings;
    let mut login = Item::new(Kind::Toggle, "Start when I sign in", Act::Do(Command::StartAtLogin));
    login.line.value = crate::platform::starts_at_login() as u8 as f32;
    let mut v = vec![
        login,
        choice!(s, Kind::Choice, "Display with the lights", display, displays(app)),
        text(Kind::Value, "Status", app.state.title()),
        note("Closing this window keeps the lights on. Backlight stays beside the clock."),
        header("Updates"),
        toggle!(s, "Check for updates automatically", check_updates),
        button(&format!("Version {} (experimental)", update::CURRENT), "Check Now", Command::CheckForUpdates),
    ];
    v.extend(offer(app));
    v.extend([
        header("Help"),
        button("Your settings stay in place until setup is finished", "Run Setup Again", Command::Setup),
        button("Describes this PC’s displays and lights, for reporting a problem", "Save Report", Command::Report),
    ]);
    v
}

// Setup

pub struct SetupPage {
    pub title: &'static str,
    pub text: &'static str,
    pub picture: i32,
    pub can_continue: bool,
    pub items: Vec<Item>,
}

fn answers(options: &[(&str, Answer)]) -> Item {
    let all: Vec<Answer> = options.iter().map(|o| o.1).collect();
    let act = Act::Wizard(Box::new(move |s, v| {
        if let Some(&a) = all.get(v as usize) {
            s.answer(a);
        }
    }));
    choose(Kind::Buttons, "", options.iter().map(|o| o.0.into()).collect(), None, act)
}

pub fn setup(app: &App, s: &Setup) -> SetupPage {
    let mut items = vec![];
    let (title, text, picture, can_continue);
    match s.step {
        Step::Connect => {
            title = "Connect your lights";
            text = "Plug the controller’s USB cable into this PC, and its power adapter into the wall.";
            picture = -1;
            can_continue = app.controller(&s.draft).is_some();
            match app.controllers.len() {
                0 if app.driver_missing => items.push(driver()),
                0 => items.push(self::text(Kind::Value, "Controller", "Looking for it…")),
                1 => items.push(self::text(Kind::Value, "Controller found", app.controllers[0].port.as_str())),
                _ => {
                    let all = controllers(app);
                    let current = all.iter().position(|c| c.0 == s.draft.controller);
                    let names = all.iter().map(|c| c.1.clone()).collect();
                    let act = Act::Wizard(Box::new(move |s, v| {
                        s.draft.controller = all.get(v as usize).and_then(|c| c.0.clone());
                    }));
                    items.push(choose(Kind::Choice, "Controller", names, current, act));
                }
            }
        }
        Step::Lights => {
            (title, text) = match s.check {
                Check::Red => (
                    "Is the strip red?",
                    "Backlight is trying to turn every light red. This can take a few seconds.",
                ),
                Check::Power => (
                    "Is the power adapter plugged in and switched on?",
                    "USB runs the controller, but the lights need their own power.",
                ),
                Check::WhichColor => {
                    ("What colour is the strip?", "Your answers tell Backlight how this strip is wired.")
                }
                Check::Green(_) => {
                    ("What colour is it now?", "Your answers tell Backlight how this strip is wired.")
                }
                Check::Confirmed => ("Your lights work", "Next, match the lights to your screen."),
                Check::GaveUp => (
                    "The strip isn’t lighting up",
                    "Check that the strip is firmly connected to the controller, then try again.",
                ),
            };
            picture = -1;
            can_continue = s.check == Check::Confirmed;
            items.push(match s.check {
                Check::Red => answers(&[
                    ("Yes", Answer::Expected),
                    ("Another Colour", Answer::Another),
                    ("Nothing Lit", Answer::Nothing),
                ]),
                Check::Power => answers(&[("Yes, It’s On", Answer::PowerIsOn)]),
                Check::WhichColor | Check::Green(_) => answers(&[
                    ("Red", Answer::Other(Base::Red)),
                    ("Green", Answer::Other(Base::Green)),
                    ("Blue", Answer::Other(Base::Blue)),
                    ("Nothing Lit", Answer::Nothing),
                ]),
                Check::Confirmed => answers(&[("Check Again", Answer::Again)]),
                Check::GaveUp => answers(&[("Try Again", Answer::Again)]),
            });
        }
        Step::LineUp => {
            let last = s.mark == 4;
            title = if last { "Move the light to the last one" } else { "Move the lit light to this corner" };
            text = if last {
                "The last one before the strip overlaps or ends, right beside where it begins. Extra lights stay off."
            } else {
                "One light on the strip is on. The corners are named as you see them from the front."
            };
            picture = s.mark as i32;
            can_continue = app.displays.iter().any(|d| Some(&d.id) == s.draft.display.as_ref());
            let names = ["Top left", "Top right", "Bottom right", "Bottom left", "Last light"];
            let mark = Act::Wizard(Box::new(|s, v| s.mark = (v as usize).min(4)));
            items.push(choose(Kind::Segments, "", names.map(String::from).into(), Some(s.mark), mark));
            let range = (1.0, s.total() as f32, 1.0);
            // Both, because a slider is quick and single steps are exact.
            for kind in [Kind::Slider, Kind::Number] {
                let act = Act::Wizard(Box::new(|s, v| s.set_position((v.round() as u16).max(1) - 1)));
                let title = if kind == Kind::Slider { "Light" } else { "One at a time" };
                let mut i = Item::new(kind, title, act);
                i.line.value = s.position() as f32 + 1.0;
                i.line.text = plain(i.line.value);
                i.line.range = range;
                items.push(i.when(s.total() > 1));
            }
            let all = displays(app);
            let current = all.iter().position(|d| d.0 == s.draft.display);
            let names = all.iter().map(|d| d.1.clone()).collect();
            let act = Act::Wizard(Box::new(move |s, v| {
                s.draft.display = all.get(v as usize).and_then(|d| d.0.clone());
            }));
            items.push(choose(Kind::Choice, "Display with the lights", names, current, act));
            let act = Act::Wizard(Box::new(|s, v| s.set_total(v as u16)));
            let mut total = Item::new(Kind::Number, "Lights on the strip", act);
            total.line.value = s.total() as f32;
            total.line.range = (1.0, 2000.0, 1.0);
            items.push(total);
            items.extend(s.problem.map(warning));
        }
        Step::Done => {
            title = "You’re all set";
            text = "Your lights now follow the screen. Backlight stays beside the clock.";
            picture = 5;
            can_continue = true;
        }
    }
    let link = match app.link {
        _ if !matches!(s.step, Step::Lights | Step::LineUp) => None,
        Status::Connected => None,
        Status::NoPort => Some("The controller is not connected. Check its USB cable."),
        Status::Busy => Some("Another app is using the lights. Quit it to continue."),
        Status::Error => Some("The controller is not responding. Unplug its USB cable and plug it back in."),
    };
    items.extend(link.map(warning));
    SetupPage { title, text, picture, can_continue, items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Store;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn leaves(at: String, v: &Value, out: &mut Vec<(String, Value)>) {
        match v {
            Value::Object(m) => m.iter().for_each(|(k, v)| leaves(format!("{at}/{k}"), v, out)),
            Value::Array(a) if a.len() == 2 || at.ends_with("gamma") => {
                a.iter().enumerate().for_each(|(i, v)| leaves(format!("{at}/{i}"), v, out))
            }
            _ => out.push((at, v.clone())),
        }
    }
    fn flat(s: &Settings) -> Vec<(String, Value)> {
        let mut out = vec![];
        leaves(String::new(), &serde_json::to_value(s).unwrap(), &mut out);
        out
    }

    /// Settings under which every control is offered.
    fn full() -> App {
        let mut a = App::new(Store::new(std::path::Path::new("/nonexistent")));
        a.settings.setup_done = true;
        a.settings.config.smoothing.kind = SmoothKind::Decay;
        a.settings.config.effect = Effect { kind: EffectKind::Fire, speed: 1.0, color: Some([1; 3]) };
        a.settings.config.music.color = Some([1; 3]);
        a.settings.display = Some("other".into());
        a.settings.controller = Some("other".into());
        a.displays = crate::platform::displays();
        a.controllers = ["1", "2"]
            .map(|n| crate::platform::Controller { id: n.into(), port: n.into() })
            .into();
        a
    }

    #[test]
    fn every_setting_has_a_control_and_no_control_breaks_them() {
        let mut touched = BTreeSet::new();
        for (source, effect) in
            [(Source::Screen, EffectKind::Fire), (Source::Effect, EffectKind::Candle), (Source::Music, EffectKind::Fire), (Source::Color, EffectKind::Fire)]
        {
            let mut a = full();
            a.settings.source = source;
            a.settings.config.effect.kind = effect;
            let before = flat(&a.settings);
            for item in Page::ALL.into_iter().flat_map(|p| page(p, &a)) {
                let (min, max, _) = item.line.range;
                // Restoring changes everything at once and would hide a missing control.
                if item.line.options == ["Restore Defaults"] {
                    continue;
                }
                for v in [min, max, 0.0, 1.0, 2.0] {
                    let mut s = a.settings.clone();
                    match &item.act {
                        Act::Set(f) => f(&mut s, v),
                        Act::SetColor(f) => f(&mut s, [v as u8, 9, 9]),
                        _ => continue,
                    }
                    let counts = item.line.kind == Kind::Number;
                    assert!(counts || s.config.validate().is_ok(), "{} = {v}", item.line.title);
                    let after = flat(&s);
                    touched.extend(before.iter().filter(|l| !after.contains(l)).map(|l| l.0.clone()));
                }
            }
        }
        // Set by setup, or by dragging lights.
        let elsewhere = ["/setup_done", "/config/layout/off"];
        let missing: Vec<_> = flat(&full().settings)
            .into_iter()
            .map(|l| l.0)
            .filter(|l| !touched.contains(l) && !elsewhere.contains(&l.as_str()))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn values_read_well() {
        assert_eq!([thousands(500), thousands(1_000_000)], ["500", "1,000,000"]);
        assert_eq!([percent(0.08), percent(0.055), percent(1.0)], ["8%", "5.5%", "100%"]);
        let a = full();
        let item = page(Page::Capture, &a).into_iter().find(|i| i.line.title == "Left").unwrap();
        let mut s = a.settings.clone();
        let Act::Set(f) = item.act else { panic!() };
        f(&mut s, 0.1234);
        assert_eq!(s.config.capture.crop.left, 0.125);
    }
}
