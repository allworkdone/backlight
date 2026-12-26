//! Ties settings, controller, recording and engine together.
use crate::editor::Editor;
use crate::platform::{self, Controller, Display, Recorder, Recording};
use crate::settings::{Settings, Source, Store};
use crate::setup::{Setup, Step};
use crate::state::{Inputs, State, Trouble};
use crate::update::{self, Update};
use backlight_engine::config::{Config, Layout, Rgb};
use backlight_engine::engine::{Engine, Mode, Status};
use std::sync::Arc;
use std::time::Instant;

pub struct App {
    pub settings: Settings,
    pub state: State,
    pub displays: Vec<Display>,
    pub controllers: Vec<Controller>,
    pub driver_missing: bool,
    /// The connection to the controller, also during setup.
    pub link: Status,
    pub setup: Option<Setup>,
    pub editor: Editor,
    pub problem: Option<&'static str>,
    pub update: Update,
    /// Lights to show in place of the picture, while the layout is edited.
    pub test: Option<Vec<Rgb>>,
    pub engine: Arc<Engine>,
    store: Store,
    unsaved: bool,
    recorder: Option<(Recording, Recorder)>,
    trouble: Trouble,
    applied: Option<Config>,
}

impl App {
    pub fn new(store: Store) -> Self {
        let settings = store.load();
        Self {
            editor: Editor::new(settings.config.layout.clone()),
            settings,
            state: State::Off,
            displays: vec![],
            controllers: vec![],
            driver_missing: false,
            link: Status::NoPort,
            setup: None,
            problem: None,
            update: Update::default(),
            test: None,
            engine: Arc::new(Engine::new()),
            store,
            unsaved: false,
            recorder: None,
            trouble: Trouble::default(),
            applied: None,
        }
    }

    /// Uses new settings if the engine accepts them.
    pub fn apply(&mut self, next: Settings) -> bool {
        if next.config.validate().is_err() {
            self.problem = Some("That value can’t be used, so the previous setting was kept.");
            return false;
        }
        self.problem = None;
        if next != self.settings {
            self.settings = next;
            self.unsaved = true;
            self.editor.sync(&self.settings.config.layout);
            self.refresh();
        }
        true
    }

    /// Tries a layout from the editor.
    pub fn try_layout(&mut self, l: Layout) -> bool {
        let mut next = self.settings.clone();
        next.config.layout = l.clone();
        if next.config.validate().is_err() {
            self.problem = Some("That doesn’t fit this strip. Check the number of lights under Device.");
            return false;
        }
        self.editor.accept(l);
        self.apply(next)
    }

    pub fn undo(&mut self, back: bool) {
        let l = if back { self.editor.undone() } else { self.editor.redone() };
        let Some(l) = l else { return };
        let mut next = self.settings.clone();
        next.config.layout = l;
        if next.config.validate().is_ok() {
            self.editor.travel(back);
            self.apply(next);
        }
    }

    pub fn save(&mut self) {
        if self.unsaved {
            // Tried again a second later if the disk is not ready.
            self.unsaved = self.store.save(&self.settings).is_err();
        }
    }

    pub fn controller(&self, s: &Settings) -> Option<&Controller> {
        let chosen = self.controllers.iter().find(|c| Some(&c.id) == s.controller.as_ref());
        chosen.or(if self.controllers.len() == 1 { self.controllers.first() } else { None })
    }

    pub fn chosen_display(&self) -> Option<&Display> {
        self.displays.iter().find(|d| Some(&d.id) == self.settings.display.as_ref())
    }

    pub fn begin_setup(&mut self) {
        self.setup = Some(Setup::new(&self.settings));
        self.refresh();
    }
    pub fn finish_setup(&mut self) {
        let Some(s) = self.setup.take() else { return };
        let next = Settings { setup_done: true, ..s.draft.clone() };
        if !self.apply(next) {
            self.setup = Some(s);
        }
        self.refresh();
    }

    /// Finds out what is plugged in. Slower than `refresh`.
    pub fn look(&mut self) {
        self.displays = platform::displays();
        self.controllers = platform::controllers();
        self.driver_missing = self.controllers.is_empty() && platform::driver_missing();
    }

    /// Runs every second, and after every change.
    pub fn refresh(&mut self) {
        update::poll(&mut self.update);

        let s = self.setup.as_ref().map_or(&self.settings, |s| &s.draft).clone();
        let step = self.setup.as_ref().map(|s| s.step);
        let mut config = platform::adapt(s.config.clone());
        // Until the corners are set, the old layout may not fit the strip being set up.
        if step.is_some_and(|s| s != Step::Done) {
            config.layout = Layout { top: 1, right: 0, bottom: 0, left: 0, position: 0, ..Layout::default() };
        }
        if self.applied.as_ref() != Some(&config) && config.validate().is_ok() {
            self.engine.set_config(config.clone());
            self.applied = Some(config);
        }

        let ready = step.is_some() || self.settings.setup_done;
        let port = self.controller(&s).map(|c| c.port.clone());
        let has_controller = port.is_some();
        self.engine.set_port(port.filter(|_| ready));
        self.link = self.engine.status();

        let display = self.displays.iter().find(|d| Some(&d.id) == s.display.as_ref()).cloned();
        let awake = platform::awake();
        // The last step of setup shows the live picture before anything is saved.
        let live = awake && step.map_or(ready && s.is_on, |s| s == Step::Done);
        let wanted = match s.source {
            _ if !live => None,
            Source::Screen => display.clone().map(|display| {
                let c = &s.config.capture;
                Recording::Picture { display, fps: c.fps, width: c.width }
            }),
            Source::Music => Some(Recording::Sound),
            _ => None,
        };
        if self.recorder.as_ref().map(|r| &r.0) != wanted.as_ref() {
            self.recorder = None; // Ends the old one first.
            self.recorder = wanted.map(|w| (w.clone(), Recorder::start(w, Arc::clone(&self.engine))));
        }
        let capture_failed = self.recorder.as_ref().is_some_and(|r| r.1.failed());

        let no_display = s.source == Source::Screen && display.is_none();
        let settled = self.trouble.has_lasted(live && (no_display || capture_failed), Instant::now());
        let inputs = Inputs {
            setup_done: self.settings.setup_done,
            is_on: s.is_on,
            source: s.source,
            has_controller,
            driver_missing: self.driver_missing,
            engine: self.link,
            has_display: display.is_some(),
            capture_failed,
            settled,
        };
        self.state = State::resolve(&inputs);

        let pattern = self.setup.as_ref().and_then(|s| s.pattern()).or_else(|| self.test.clone());
        self.engine.set_test(pattern.filter(|_| awake));
        self.engine.set_mode(match s.source {
            _ if !live => Mode::Off,
            Source::Color => Mode::Color(s.fixed_color),
            Source::Effect => Mode::Effect,
            // Short trouble, such as a new resolution, keeps the last colours.
            _ if settled => Mode::Off,
            Source::Screen => Mode::Screen,
            Source::Music => Mode::Music,
        });
    }

    /// Turns the strip off and keeps the settings.
    pub fn shutdown(&mut self) {
        self.save();
        self.recorder = None;
        self.engine.stop();
    }
}
