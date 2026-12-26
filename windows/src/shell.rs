//! Connects the window and the tray to the app.
use crate::app::App;
use crate::editor::{self, Edge};
use crate::platform;
use crate::rows::{self, Act, Command, Item, Line, Page};
use crate::settings::{Settings, Source, Store};
use crate::setup::Step;
use crate::state::State;
use crate::update;
use crate::{Light, Main, Row, Tray, Ui};
use backlight_engine::config::{Layout, Rgb};
use slint::{Color, ComponentHandle, Global, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub struct Shell {
    pub app: RefCell<App>,
    pub window: Main,
    tray: Option<Tray>,
    acts: RefCell<Vec<Act>>,
    lines: RefCell<Vec<Line>>,
    rows: RefCell<Rc<VecModel<Row>>>,
    lights: Rc<VecModel<Light>>,
    /// Draw every control again, because one shows a value that was not accepted.
    stale: Cell<bool>,
    /// Whether to ask before setup replaces lights placed by hand.
    replacing: Cell<bool>,
    ticks: Cell<u32>,
    clock: Timer,
    preview: Timer,
}

thread_local!(static SHELL: OnceCell<Rc<Shell>> = const { OnceCell::new() });

fn shell() -> Option<Rc<Shell>> {
    SHELL.with(|s| s.get().cloned())
}
/// Runs once the current event is over, as controls cannot be replaced while they report a change.
fn later(f: fn(&Shell)) {
    Timer::single_shot(Duration::ZERO, move || {
        if let Some(s) = shell() {
            f(&s);
        }
    });
}
fn color(c: Rgb) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}
fn strings(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(v.into_iter().map(SharedString::from)))
}
fn row(l: &Line, options: Option<ModelRc<SharedString>>) -> Row {
    Row {
        kind: l.kind,
        title: l.title.as_str().into(),
        text: l.text.as_str().into(),
        value: l.value,
        minimum: l.range.0,
        maximum: l.range.1,
        step: l.range.2,
        options: options.unwrap_or_else(|| strings(l.options.clone())),
        color: color(l.color),
        calibrates: l.calibrates,
        enabled: l.enabled,
    }
}

pub fn start(store: Store, hidden: bool) -> Result<Rc<Shell>, slint::PlatformError> {
    let window = Main::new()?;
    // Without a tray the window is the only way to reach the app, so it has to show.
    let tray = Tray::new().ok();
    let lights = Rc::new(VecModel::default());
    let shell = Rc::new(Shell {
        app: RefCell::new(App::new(store)),
        window,
        tray,
        acts: RefCell::default(),
        lines: RefCell::default(),
        rows: RefCell::default(),
        lights: Rc::clone(&lights),
        stale: Cell::new(true),
        replacing: Cell::new(false),
        ticks: Cell::new(0),
        clock: Timer::default(),
        preview: Timer::default(),
    });
    let _ = SHELL.with(|s| s.set(Rc::clone(&shell)));
    Ui::get(&shell.window).set_lights(ModelRc::from(lights));
    connect(&shell);
    platform::watch(shell.app.borrow().engine.clone(), |show| {
        let Some(s) = self::shell() else { return };
        s.app.borrow_mut().look();
        s.refresh();
        if show {
            s.open();
        }
    });
    {
        let mut app = shell.app.borrow_mut();
        app.look();
        if !app.settings.setup_done {
            app.begin_setup();
        }
    }
    shell.refresh();
    if !hidden || shell.tray.is_none() || !shell.app.borrow().settings.setup_done {
        shell.open();
    }
    shell.clock.start(TimerMode::Repeated, Duration::from_secs(1), || {
        if let Some(s) = self::shell() {
            s.tick();
        }
    });
    Ok(shell)
}

fn connect(shell: &Rc<Shell>) {
    let ui = Ui::get(&shell.window);
    macro_rules! on {
        ($on:ident, |$s:ident $(, $a:ident)*| $body:expr) => {{
            let weak = Rc::downgrade(shell);
            ui.$on(move |$($a),*| {
                if let Some($s) = weak.upgrade() {
                    $body;
                    later(Shell::refresh);
                }
            });
        }};
    }
    on!(on_changed, |s, i, v| s.changed(i as usize, v));
    on!(on_coloured, |s, i, c| s.coloured(i as usize, [c.red(), c.green(), c.blue()]));
    on!(on_press, |s, x, y, rx, ry, extending| {
        s.app.borrow_mut().editor.press((x, y), (rx, ry), extending)
    });
    on!(on_drag, |s, x, y, rx, ry| s.edit(|e| e.drag((x, y), (rx, ry))));
    on!(on_release, |s| s.app.borrow_mut().editor.release());
    on!(on_pick, |s, i| s.app.borrow_mut().editor.select(Some(i as usize), false));
    on!(on_deselect, |s| s.app.borrow_mut().editor.select(None, false));
    on!(on_step, |s, by, extending| s.app.borrow_mut().editor.step(by, extending));
    on!(on_nudge, |s, x, y| s.edit(|e| Some(e.moved(x, y))));
    on!(on_place, |s, edge, text| {
        if let Ok(v) = text.trim().replace(',', ".").parse::<f32>()
            && v.is_finite()
        {
            s.edit(|e| Some(e.placed(Edge::ALL[edge as usize], v / 100.0)));
        }
    });
    on!(on_toggle_off, |s| s.edit(|e| Some(e.toggled())));
    on!(on_reset, |s| s.edit(|e| Some(e.reset())));
    on!(on_reset_all, |s| s.edit(|e| Some(e.all_reset())));
    on!(on_travel, |s, back| s.app.borrow_mut().undo(back));
    on!(on_answer, |s, yes| s.answer(yes));
    on!(on_setup_go, |s, forward| s.go(forward));
    on!(on_setup_cancel, |s| s.app.borrow_mut().setup = None);
    shell.window.on_page_changed(|| {
        later(|s| {
            s.app.borrow_mut().problem = None;
            s.stale.set(true);
            s.refresh();
        })
    });
    shell.window.window().on_close_requested(|| {
        later(|s| {
            // Lets the strip go back to the picture.
            s.app.borrow_mut().setup = None;
            s.app.borrow_mut().save();
            s.refresh();
            if s.tray.is_none() {
                let _ = slint::quit_event_loop();
            }
        });
        slint::CloseRequestResponse::HideWindow
    });
    if let Some(tray) = &shell.tray {
        tray.on_open(|| later(Shell::open));
        tray.on_switch(|| {
            later(|s| {
                let on = s.app.borrow().settings.is_on;
                s.set(|s| s.is_on = !on);
                s.refresh();
            })
        });
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
    }
}

impl Shell {
    pub fn open(&self) {
        let _ = self.window.show();
        self.window.window().set_minimized(false);
        platform::bring_forward();
        self.refresh();
    }

    fn tick(&self) {
        let n = self.ticks.get() + 1;
        self.ticks.set(n);
        {
            let mut app = self.app.borrow_mut();
            app.save();
            // Windows tells about most changes. This finds the rest.
            if n.is_multiple_of(5) {
                app.look();
            }
            if app.settings.check_updates && n > 5 && update::is_due(&app.update) {
                update::check(&mut app.update, true);
            }
        }
        self.refresh();
    }

    // Changes

    fn set(&self, change: impl Fn(&mut Settings)) {
        let mut app = self.app.borrow_mut();
        let mut next = app.settings.clone();
        change(&mut next);
        let layout = next.config.layout.clone();
        let accepted = if layout == app.settings.config.layout {
            app.apply(next)
        } else if app.editor.needs_consent(&layout) {
            app.editor.pending = Some(layout);
            false
        } else {
            app.try_layout(layout)
        };
        if !accepted {
            self.stale.set(true);
        }
    }

    fn changed(&self, i: usize, v: f32) {
        let acts = self.acts.borrow();
        match acts.get(i) {
            Some(Act::Set(f)) => self.set(|s| f(s, v)),
            Some(Act::Wizard(f)) => {
                if let Some(s) = &mut self.app.borrow_mut().setup {
                    f(s, v);
                }
            }
            Some(Act::Do(c)) => self.run(*c, v),
            _ => (),
        }
    }
    fn coloured(&self, i: usize, c: Rgb) {
        if let Some(Act::SetColor(f)) = self.acts.borrow().get(i) {
            self.set(|s| f(s, c));
        }
    }

    fn run(&self, c: Command, v: f32) {
        let mut app = self.app.borrow_mut();
        match c {
            Command::StartAtLogin => {
                if !platform::set_starts_at_login(v > 0.0) {
                    app.problem = Some("Windows did not allow this change.");
                    self.stale.set(true);
                }
            }
            Command::Setup => app.begin_setup(),
            Command::CheckForUpdates => update::check(&mut app.update, false),
            Command::Open(link) => platform::open(link),
            Command::Report => {
                let file = platform::data_folder().join("report.txt");
                let folder = std::fs::create_dir_all(platform::data_folder());
                if folder.and_then(|()| std::fs::write(&file, report(&app))).is_ok() {
                    platform::open(&file.to_string_lossy());
                } else {
                    app.problem = Some("The report could not be saved.");
                }
            }
        }
    }

    fn edit(&self, change: impl Fn(&mut editor::Editor) -> Option<Layout>) {
        let mut app = self.app.borrow_mut();
        if let Some(l) = change(&mut app.editor) {
            app.try_layout(l);
        }
    }

    fn answer(&self, yes: bool) {
        self.stale.set(true);
        if self.replacing.take() {
            if yes {
                self.finish_line_up();
            }
            return;
        }
        let mut app = self.app.borrow_mut();
        if yes {
            if let Some(l) = app.editor.agreed() {
                app.try_layout(l);
            }
        } else {
            app.editor.pending = None;
        }
    }

    // Setup

    fn go(&self, forward: bool) {
        let mut guard = self.app.borrow_mut();
        let app = &mut *guard;
        let controller = app.setup.as_ref().and_then(|s| app.controller(&s.draft)).map(|c| c.id.clone());
        let displays = &app.displays;
        let Some(s) = &mut app.setup else { return };
        match (s.step, forward) {
            (Step::Connect, true) => {
                s.draft.controller = controller;
                s.begin_check();
                s.step = Step::Lights;
            }
            (Step::Lights, true) => {
                if displays.len() == 1 && s.draft.display.as_ref() != Some(&displays[0].id) {
                    s.draft.display = Some(displays[0].id.clone());
                }
                s.step = Step::LineUp;
            }
            (Step::LineUp, true) if s.replaces_manual_changes() => self.replacing.set(true),
            (Step::LineUp, true) => {
                drop(guard);
                self.finish_line_up();
            }
            (Step::Done, true) => app.finish_setup(),
            (Step::LineUp, false) => {
                s.begin_check();
                s.step = Step::Lights;
            }
            (Step::Done, false) => s.step = Step::LineUp,
            (_, false) => s.step = Step::Connect,
        }
    }
    fn finish_line_up(&self) {
        if let Some(s) = &mut self.app.borrow_mut().setup
            && s.apply_marks()
        {
            s.step = Step::Done;
        }
    }

    // Showing

    fn page(&self) -> Page {
        Page::ALL[(Ui::get(&self.window).get_page() as usize).min(5)]
    }

    /// Brings lights and window in line with the app.
    pub fn refresh(&self) {
        let visible = self.window.window().is_visible();
        let page = self.page();
        {
            let mut app = self.app.borrow_mut();
            let total = app.settings.config.device.total as usize;
            let chosen = &app.editor.selection;
            // Lights up the chosen lights on the strip, so they can be matched to the picture.
            let test = (visible && page == Page::Layout && !chosen.is_empty())
                .then(|| (0..total).map(|i| [if chosen.contains(&i) { 255 } else { 0 }; 3]).collect());
            app.test = test;
            app.refresh();
        }
        let app = self.app.borrow();
        if let Some(t) = &self.tray {
            t.set_status(app.state.title().into());
            t.set_on(app.settings.is_on);
        }
        if !visible {
            self.preview.stop();
            return;
        }
        let ui = Ui::get(&self.window);
        let items = if let Some(s) = &app.setup {
            let p = rows::setup(&app, s);
            ui.set_setup_step(s.step as i32);
            ui.set_setup_title(p.title.into());
            ui.set_setup_text(p.text.into());
            ui.set_setup_picture(p.picture);
            ui.set_can_continue(p.can_continue);
            p.items
        } else {
            rows::page(page, &app)
        };
        if ui.get_in_setup() != app.setup.is_some() {
            ui.set_in_setup(app.setup.is_some());
            self.stale.set(true);
        }
        self.show(items);
        ui.set_problem(app.problem.unwrap_or_default().into());
        ui.set_status(title(&app).into());
        ui.set_advice(app.state.advice().into());
        ui.set_good(app.state == State::Running);

        let e = &app.editor;
        ui.set_selection(match e.selection.len() {
            0 => "Click a light to adjust it".into(),
            1 => slint::format!("Light {}", e.selection.first().unwrap() + 1),
            n => slint::format!("{n} lights"),
        });
        ui.set_has_selection(!e.selection.is_empty());
        ui.set_selection_off(e.selection_is_off());
        ui.set_can_undo(e.can_undo());
        ui.set_can_redo(e.can_redo());
        ui.set_has_manual(editor::has_manual_changes(&e.layout));
        let first = e.selection.first().and_then(|&i| e.rects().get(i).copied());
        let edges = Edge::ALL.map(|edge| first.map_or(String::new(), |r| format!("{:.2}", edge.of(&r) * 100.0)));
        if ui.get_edges().iter().ne(edges.iter().map(SharedString::from)) {
            ui.set_edges(strings(edges.into()));
        }

        ui.set_asking(self.replacing.get() || e.pending.is_some());
        let (question, explanation, agree) = if self.replacing.get() {
            (
                "Replace the lights you placed by hand?",
                "The corners moved, so positions you set for single lights no longer fit.",
                "Replace",
            )
        } else {
            (
                "Discard the lights you placed by hand?",
                "This change gives lights new places, so positions you set for single lights no longer fit.",
                "Discard",
            )
        };
        ui.set_question(question.into());
        ui.set_explanation(explanation.into());
        ui.set_agree(agree.into());

        let live = match &app.setup {
            Some(s) => s.step == Step::Done,
            None => matches!(page, Page::Home | Page::Layout),
        };
        drop(app);
        if live {
            self.draw_lights();
            if !self.preview.running() {
                self.preview.start(TimerMode::Repeated, Duration::from_millis(100), || {
                    if let Some(s) = shell() {
                        s.draw_lights();
                    }
                });
            }
        } else {
            self.preview.stop();
        }
    }

    fn show(&self, items: Vec<Item>) {
        let (lines, acts): (Vec<Line>, Vec<Act>) = items.into_iter().map(|i| (i.line, i.act)).unzip();
        *self.acts.borrow_mut() = acts;
        let mut old = self.lines.borrow_mut();
        let same = |a: &Line, b: &Line| (a.kind, &a.title, &a.options, a.range) == (b.kind, &b.title, &b.options, b.range);
        let fits = old.len() == lines.len() && old.iter().zip(&lines).all(|(a, b)| same(a, b));
        if self.stale.take() || !fits {
            let rows = Rc::new(VecModel::from_iter(lines.iter().map(|l| row(l, None))));
            Ui::get(&self.window).set_rows(ModelRc::from(Rc::clone(&rows)));
            *self.rows.borrow_mut() = rows;
        } else {
            let rows = self.rows.borrow();
            for (i, l) in lines.iter().enumerate().filter(|(i, l)| old[*i] != **l) {
                let options = rows.row_data(i).map(|r| r.options);
                rows.set_row_data(i, row(l, options));
            }
        }
        *old = lines;
    }

    fn draw_lights(&self) {
        let app = self.app.borrow();
        let (rects, aspect) = match &app.setup {
            Some(s) => {
                let e = editor::Editor::new(s.draft.config.layout.clone());
                let d = app.displays.iter().find(|d| Some(&d.id) == s.draft.display.as_ref());
                (e.rects(), d.map(|d| d.aspect))
            }
            None => (app.editor.rects(), app.chosen_display().map(|d| d.aspect)),
        };
        Ui::get(&self.window).set_aspect(aspect.unwrap_or(16.0 / 9.0));
        let leds = app.engine.leds();
        let edits = app.setup.is_none() && self.page() == Page::Layout;
        let count = rects.len();
        for (i, r) in rects.into_iter().enumerate() {
            let light = Light {
                x: r.hmin,
                y: r.vmin,
                width: r.hmax - r.hmin,
                height: r.vmax - r.vmin,
                color: color(leds.get(i).copied().unwrap_or_default()),
                selected: edits && app.editor.selection.contains(&i),
                off: app.setup.is_none() && app.editor.is_off(i),
            };
            match self.lights.row_data(i) {
                Some(old) if old == light => (),
                Some(_) => self.lights.set_row_data(i, light),
                None => self.lights.push(light),
            }
        }
        while self.lights.row_count() > count {
            self.lights.remove(self.lights.row_count() - 1);
        }
    }
}

fn title(app: &App) -> String {
    match app.chosen_display() {
        Some(d) if app.state == State::Running && app.settings.source == Source::Screen => {
            format!("{} – Connected", d.name)
        }
        _ => app.state.title().into(),
    }
}

/// What is needed to find a problem on a PC nobody can look at.
pub fn report(app: &App) -> String {
    let lit = app.engine.leds().iter().filter(|l| **l != [0; 3]).count();
    let mut s = format!("Backlight {} (experimental, Windows)\n\n", update::CURRENT);
    s += &format!("State: {:?}\nConnection: {:?}\nLights lit: {lit}\n", app.state, app.link);
    s += &format!("CH340 without a driver: {}\n\nDisplays:\n", app.driver_missing);
    for d in &app.displays {
        s += &format!("  {} on {}, {:.3}, {}\n", d.name, d.device, d.aspect, d.id);
    }
    s += "\nControllers:\n";
    for c in &app.controllers {
        s += &format!("  {} ({})\n", c.port, c.id);
    }
    s + "\nSettings:\n" + &serde_json::to_string_pretty(&app.settings).unwrap_or_default() + "\n"
}

/// Saves a picture of every page and quits. Only for checking the interface.
#[cfg(debug_assertions)]
pub fn take_pictures(folder: std::path::PathBuf) {
    let scenes: Vec<(&str, fn(&Shell))> = vec![
        ("setup-1", |_| ()),
        ("setup-2", |s| {
            s.app.borrow_mut().setup.as_mut().unwrap().begin_check();
            s.app.borrow_mut().setup.as_mut().unwrap().step = Step::Lights;
        }),
        ("setup-3", |s| {
            let mut app = s.app.borrow_mut();
            let first = app.displays.first().map(|d| d.id.clone());
            let setup = app.setup.as_mut().unwrap();
            (setup.step, setup.draft.display) = (Step::LineUp, first);
        }),
        ("setup-4", |s| s.finish_line_up()),
        ("home", |s| s.app.borrow_mut().finish_setup()),
        ("home-colour", |s| s.set(|s| s.source = Source::Color)),
        ("home-effect", |s| {
            s.set(|s| {
                s.source = Source::Effect;
                s.config.effect.kind = backlight_engine::config::EffectKind::Candle;
            })
        }),
        ("home-music", |s| s.set(|s| s.source = Source::Music)),
        ("layout", |s| {
            s.set(|s| s.source = Source::Screen);
            Ui::get(&s.window).set_page(1);
            s.app.borrow_mut().editor.select(Some(30), false);
            s.app.borrow_mut().editor.select(Some(33), true);
        }),
        ("layout-question", |s| {
            s.edit(|e| Some(e.moved(0.0, 0.05)));
            s.set(|s| s.config.layout.top = 30);
        }),
        ("colour", |s| {
            s.answer(false);
            Ui::get(&s.window).set_page(2);
        }),
        ("capture", |s| Ui::get(&s.window).set_page(3)),
        ("device", |s| Ui::get(&s.window).set_page(4)),
        ("general", |s| Ui::get(&s.window).set_page(5)),
        ("dark-general", |s| s.window.invoke_use_dark(true)),
        ("dark-home", |s| Ui::get(&s.window).set_page(0)),
    ];
    if let Some(s) = shell() {
        s.window.invoke_use_dark(false);
    }
    let timer = Rc::new(Timer::default());
    let (held, step) = (Rc::clone(&timer), Cell::new(0));
    timer.start(TimerMode::Repeated, Duration::from_millis(900), move || {
        let Some(s) = shell() else { return };
        let _ = &held;
        let n = step.replace(step.get() + 1);
        if n > 0 {
            let name = folder.join(format!("{:02}-{}.bmp", n, scenes[n - 1].0));
            match s.window.window().take_snapshot() {
                Ok(p) => std::fs::write(&name, bitmap(&p)).unwrap(),
                Err(e) => println!("{}: {e}", name.display()),
            }
        }
        match scenes.get(n) {
            Some(scene) => {
                scene.1(&s);
                s.refresh();
                println!("{}: {:?}, {} lights lit", scene.0, s.app.borrow().state, {
                    s.app.borrow().engine.leds().iter().filter(|l| **l != [0; 3]).count()
                });
            }
            None => {
                println!("{}", report(&s.app.borrow()));
                let _ = slint::quit_event_loop();
            }
        }
    });
}

#[cfg(debug_assertions)]
fn bitmap(p: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) -> Vec<u8> {
    let size = p.width() * p.height() * 4;
    let mut b = b"BM".to_vec();
    b.extend([size + 54, 0, 54, 40, p.width()].iter().flat_map(|n| n.to_le_bytes()));
    b.extend((-(p.height() as i32)).to_le_bytes());
    b.extend([1, 0, 32, 0]);
    b.extend([0u32, size, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
    b.extend(p.as_slice().iter().flat_map(|c| [c.b, c.g, c.r, 255]));
    b
}
