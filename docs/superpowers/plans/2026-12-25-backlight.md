# Backlight Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A native Mac menu bar app that drives an Adalight LED strip from the screen, with in-app setup and Hyperion-level layout and colour settings.

**Architecture:** A Rust static library turns frames into serial bytes on its own thread. A SwiftUI app owns windows, USB detection, capture and settings, and talks to the engine through a small C ABI. Configuration crosses as one JSON document; frames cross as raw BGRA.

**Tech Stack:** Rust stable (`serde`, `serde_json`, `serialport` 4.10, `palette` 0.7; `libc` for tests), Swift 6 / SwiftUI, ScreenCaptureKit, IOKit, ServiceManagement, Swift Package Manager, Swift Testing.

**Spec:** `docs/superpowers/specs/2026-12-25-backlight-design.md`

## Global Constraints

- macOS 26 minimum (`MACOSX_DEPLOYMENT_TARGET=26.0`), Apple Silicon, not sandboxed, no network ports.
- Bundle id `dev.allworkdone.backlight`; `LSUIElement` true; signed with the same Apple Development identity every build.
- cargo is at `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin`; scripts add it to PATH. Do not reinstall Rust.
- Commits: author and committer `allworkdone <raj635321@gmail.com>` (set in the repo). No assistant attribution anywhere.
- System components, SF Symbols, system font and accent colour. No custom blur. No port name, baud rate or browser in the normal path.
- No task before 12 opens the real serial port or quits Hyperion.
- Hyperion formulas: tag 2.0.16 of `hyperion-project/hyperion.ng` (MIT). Keep its copyright notice in `THIRD_PARTY.md`.

## Review Focus

1. Strip unplugged mid-frame: the engine never blocks or crashes, and recovers (Task 5).
2. Malformed or out-of-range config, such as a zero-size rectangle or 0 LEDs: rejected, previous config stays active (Tasks 1, 6).
3. Regions smaller than one pixel or touching the frame edge: always at least one pixel, never out of bounds (Task 3).
4. Unreadable saved settings after an update: defaults load, and the old data is kept under a backup key (Task 7).
5. Changing LED counts after hand-placing lights: asks first; Cancel leaves everything unchanged (Task 11).

## Files

    engine/Cargo.toml            crate `backlight_engine`, crate-type staticlib + rlib
    engine/src/config.rs         config types, defaults, validation
    engine/src/adalight.rs       frame bytes
    engine/src/layout.rs         rectangles, overrides, setup marks
    engine/src/sample.rs         averaging
    engine/src/bars.rs           black bar detection
    engine/src/color.rs          calibration pipeline
    engine/src/smooth.rs         smoothing
    engine/src/engine.rs         thread, port, state
    engine/src/ffi.rs            C ABI
    app/Package.swift            targets CBacklight, BacklightKit, Backlight, BacklightKitTests
    app/Sources/CBacklight/      backlight.h, module map
    app/Sources/BacklightKit/    Config, Engine, SettingsStore, ControllerFinder, Displays,
                                 ScreenCapture, HyperionConflict, AppModel, SetupModel, LayoutEditorModel
    app/Sources/Backlight/       App, MenuPanel, SetupWindow, StripPreview, LayoutEditor, Settings panes
    scripts/build-app.sh         cargo build, swift build, bundle, sign
    scripts/test.sh              cargo test, swift test

---

### Task 1: Config and Adalight frame

**Files:** Create `engine/Cargo.toml`, `src/lib.rs`, `config.rs`, `adalight.rs`, `.gitignore`. Tests inline in each module (all engine tasks).

**Produces:**
```rust
pub type Rgb = [u8; 3];
pub struct Rect { pub hmin: f32, pub hmax: f32, pub vmin: f32, pub vmax: f32 }   // 0..=1
pub struct Config { device: Device, layout: Layout, color: Color, smoothing: Smoothing, bars: Bars, capture: Capture }
impl Config { pub fn parse(json: &str) -> Result<Config, ConfigError> }  // ConfigError::{Json(String), Range(&'static str)}
pub fn encode(leds: &[Rgb], total: u16, order: Order, out: &mut Vec<u8>)
```
All config types derive serde with `default`; fields are public. Fields, defaults and allowed ranges:

| Struct | Fields |
|---|---|
| Device | `total` 150 (1..=2000), `speed` 1000000 (0 or 9600..=4000000; 0 = leave unset, for tests), `order` "rgb" (six permutations), `rewrite_ms` 1000 (100..=10000), `latch_ms` 30 (0..=1000) |
| Layout | `top` 36, `bottom` 36, `left` 21, `right` 21, `gap_len` 0, `gap_pos` 0, `position` 93, `reverse` false, `hdepth` 0.08, `vdepth` 0.05, `overlap` 0, `edge_gap` 0, `corners` {tl,tr,br,bl as [h,v]} = unit square, `off: Vec<u16>`, `overrides: BTreeMap<u16, Rect>` |
| Color | `mapping` "mean" / "squared" / "dominant" / "screen"; `brightness` 100, `compensation` 100 (0..=100); `gamma` [2.2;3] (0.1..=5); `saturation_gain`, `brightness_gain` 1 (0..=10); `red`..`white` calibration Rgb, pure colours; `backlight_threshold` 0 (0..=100); `backlight_colored` false |
| Smoothing | `enabled` true, `kind` "linear" / "decay", `time_ms` 150 (1..=5000), `hz` 25 (1..=200), `decay` 1 (1..=20), `delay_ms` 0 (0..=2048) |
| Bars | `enabled` true, `threshold` 0.05 (0..=1), `mode` "default" / "classic" / "osd" / "letterbox", `hold_frames` 50, `max_inconsistent` 10, `blur` 1 |
| Capture | `fps` 25 (1..=60), `width` 320 (64..=1280), `crop` {left,right,top,bottom} 0 (0..=0.45) |

- [ ] Tests: `parse("{}")` equals `Config::default()`; default round-trips through JSON; rejected: `total` 0, generated LED count above `total`, override with `hmax <= hmin` or outside 0..=1, NaN gamma, unknown `order`.
- [ ] Test `frame_150`: length 456; starts `[0x41,0x64,0x61,0x00,0x95,0xC0]`; with 114 LEDs given, bytes from 6+342 on are zero; order "grb" sends `[1,2,3]` as `[2,1,3]`.
- [ ] Run `cargo test` in `engine/`: fails to compile. Implement. Run again: pass.
- [ ] Commit `feat(engine): add config and Adalight framing`.

### Task 2: Layout

**Files:** Create `engine/src/layout.rs`, fixture `engine/tests/fixtures/leds.json` (only the 114-entry `leds` array from the working Hyperion config, no other settings).

**Consumes:** `Layout`, `Rect`.
**Produces:**
```rust
pub fn generate(l: &Layout) -> Vec<Rect>             // before overrides
pub fn resolve(l: &Layout) -> Vec<Option<Rect>>      // overrides applied, None = off
pub struct Marks { pub tl: u16, pub tr: u16, pub br: u16, pub bl: u16, pub last: u16 }
pub fn from_marks(m: Marks, base: &Layout) -> Result<Layout, ConfigError>  // clears off and overrides
```
Port `createClassicLedLayout` from `assets/webconfig/js/content_leds.js`: order top, right, bottom, left; remove the gap; rotate by `position`; then reverse; round to 4 decimals. `edge_gap` is halved before use, as in `createClassicLeds`.

`from_marks`: a mark is the first LED after that corner in wiring direction. Clockwise if indices ascend cyclically in order tl, tr, br, bl; `reverse` if they descend; otherwise a range error. The edge containing the strip's two ends has `covered` LEDs = those before the first mark plus those from the last mark to `last`. Its size is max(covered, opposite edge); any shortfall becomes the gap between the two ends.

- [ ] Test `matches_hyperion`: default layout equals the fixture, all 114 rectangles within 0.0001.
- [ ] Test `marks_known_kit`: tl 21, tr 57, br 78, bl 0, last 113 gives top 36, right 21, bottom 36, left 21, position 93, no gap, not reversed.
- [ ] Test `marks_mid_edge`: tl 39, tr 75, br 96, bl 18, last 113 gives the same four counts; LED 0 lies on the bottom edge directly left of LED 113.
- [ ] Test `marks_reversed`: the known kit wired the other way gives the mirror image: LED i's rectangle equals the clockwise LED i's with `h` mirrored.
- [ ] Test `marks_with_gap`: known kit with `last` 109 gives bottom 36, `gap_len` 4, and LED 109 ends 4 LED widths before the bottom-left corner.
- [ ] Test overrides: override 37 changes only LED 37; off 5 gives `None` at 5; marks out of order return an error.
- [ ] Fail, implement, pass. Commit `feat(engine): generate LED layout`.

### Task 3: Sampling and black bars

**Files:** Create `engine/src/sample.rs`, `engine/src/bars.rs`.

**Produces:**
```rust
pub struct Frame<'a> { pub data: &'a [u8], pub width: usize, pub height: usize, pub stride: usize }  // BGRA
pub struct Area { pub x: usize, pub y: usize, pub w: usize, pub h: usize }
pub fn sample(f: &Frame, area: Area, leds: &[Option<Rect>], mapping: Mapping, out: &mut Vec<Rgb>)
pub struct BarDetector; impl BarDetector { pub fn new(c: &Bars) -> Self; pub fn update(&mut self, f: &Frame, area: Area) -> Area }
```
`squared` is the root of the mean of squares. `dominant` is the mean of the fullest bucket at 4 bits per channel. Detector modes are ported from `BlackBorderDetector.h`, consistency counting from `BlackBorderProcessor::updateBorder`, except that a frame with no detectable border never changes the current one. Pixel is black when every channel is below `ceil(threshold * 255)`. `blur` widens a non-zero bar by that many pixels.

- [ ] Sampling tests: left half red, right half blue gives red for LED 0 and blue for LED 57; two pixels 0 and 255 give 127 (mean) and 180 (squared); 60% green, 40% red gives pure green (dominant); an off LED is black; stride wider than the row is respected.
- [ ] Edge tests: a 0.0001-wide region returns its one pixel; region `hmin 1.0` clamps to the last column; a 1x1 frame works for all mappings.
- [ ] Bars tests on 320x180: white picture with 20 px bars top and bottom gives y 21, h 138 after 51 identical frames, and is unchanged at 30; pillarbox likewise on x; 5 odd frames do not reset it; 1000 black frames leave the area as it was; `letterbox` mode ignores side bars.
- [ ] Fail, implement, pass. Commit `feat(engine): sample screen regions and skip black bars`.

### Task 4: Colour and smoothing

**Files:** Create `engine/src/color.rs`, `engine/src/smooth.rs`, `THIRD_PARTY.md`.

**Produces:**
```rust
pub struct Adjuster; impl Adjuster { pub fn new(c: &Color) -> Self; pub fn apply(&self, leds: &mut [Rgb]) }
pub struct Smoother; impl Smoother { pub fn new(c: &Smoothing) -> Self;
    pub fn set_target(&mut self, leds: &[Rgb], now_ms: u64); pub fn tick(&mut self, now_ms: u64) -> Option<Vec<Rgb>> }
```
Port `RgbTransform.cpp`, `RgbChannelAdjustment.cpp` and `MultiColorAdjustment::applyAdjustment` with their integer arithmetic; saturation and brightness gain use `palette::Okhsv`, skipped when both are 1. Linear smoothing reaches the target `time_ms` after it was set. Decay averages the targets of the last `time_ms`, each weighted by how long it was shown times `(1 - age/time_ms)^decay`. `delay_ms` delays output. `tick` returns `None` when nothing changed.

- [ ] Colour tests: gamma 2.2 maps grey 128 to 55 per channel before calibration; defaults map white to 85,85,85, yellow to 128,128,0 and red to 255,0,0; compensation 0 maps white to 255,255,255; brightness 50 maps red to 85,0,0; brightness 0 is black; red calibration `[255,40,0]` maps red to that; threshold 0 keeps black at 0; threshold 20 lifts black to an equal grey above 0; saturation gain 0 gives equal channels within 1.
- [ ] Smoothing tests (0 to 200, 150 ms): 100±2 at 75 ms, 200 at 150 ms, then `None`; retargeting midway never jumps; delay 100 shows nothing new before 100 ms; decay settles on a constant target; disabled returns the target at once; a changed LED count adopts the new target at once.
- [ ] Fail, implement, pass. Commit `feat(engine): add colour calibration and smoothing`.

### Task 5: Engine thread and serial output

**Files:** Create `engine/src/engine.rs`, `engine/tests/pty.rs`.

**Produces:**
```rust
pub enum Mode { Off, Screen, Color(Rgb) }
pub enum Status { NoPort = 0, Connected = 1, Busy = 2, Error = 3 }
pub struct Engine;  // Send + Sync, all methods take &self
impl Engine { pub fn new() -> Self; pub fn set_config(&self, c: Config); pub fn set_port(&self, p: Option<String>);
  pub fn set_mode(&self, m: Mode); pub fn push_frame(&self, f: &Frame); pub fn set_test(&self, leds: Option<Vec<Rgb>>);
  pub fn status(&self) -> Status; pub fn leds(&self) -> Vec<Rgb>; pub fn shutdown(self) }
```
One thread does all processing and writing. `push_frame` copies into a single latest-frame slot and returns. The thread ticks at `smoothing.hz`, honours `latch_ms`, and rewrites the last output every `rewrite_ms`. Open with 8N1, exclusive access, 200 ms write timeout; retry a failed port every 2 s. EBUSY is `Busy`. `set_test` skips colour adjustment and smoothing but keeps byte order. Fixed colour uses adjustment and smoothing. Off, `shutdown` and closing a port write one black frame.

- [ ] Pty tests (`speed` 0): colour red arrives as a valid 456-byte frame with 114 red LEDs then 36 black; no input change still produces a frame within 1.2 s; Off sends black; shutdown's last frame is black and returns within 1 s.
- [ ] Failure tests: closing the pty master mid-stream gives `Error` within 3 s, and `set_port` with a new pty gives `Connected`; a pty nobody reads does not delay `push_frame` beyond 5 ms or `shutdown` beyond 1 s; a missing path gives `Error`.
- [ ] Test: 100 frames pushed at once are not queued; output follows the last one.
- [ ] Fail, implement, pass; `cargo clippy -- -D warnings` clean. Commit `feat(engine): drive the strip from a serial thread`.

### Task 6: C ABI, Swift package and app bundle

**Files:** Create `engine/src/ffi.rs`, `app/Package.swift`, `app/Sources/CBacklight/include/{backlight.h,module.modulemap}`, `BacklightKit/{Config,Engine}.swift`, `Backlight/App.swift`, `app/Resources/{Info.plist}`, `scripts/{build-app,test}.sh`, `app/Tests/BacklightKitTests/EngineTests.swift`.

**Produces (C):**
```c
typedef struct BLEngine BLEngine;
BLEngine *bl_create(void);
void bl_destroy(BLEngine *);
int32_t bl_set_config(BLEngine *, const char *json);            // 0 ok, -1 bad JSON, -2 out of range
void bl_set_port(BLEngine *, const char *path_or_null);
void bl_set_mode(BLEngine *, int32_t mode, uint8_t r, uint8_t g, uint8_t b);  // 0 off, 1 screen, 2 colour
void bl_push_frame(BLEngine *, const uint8_t *bgra, uint32_t w, uint32_t h, uint32_t stride);
void bl_set_test(BLEngine *, const uint8_t *rgb, uint32_t leds); // 0 leds ends the test
int32_t bl_status(BLEngine *);
uint32_t bl_copy_leds(BLEngine *, uint8_t *rgb, uint32_t max_leds);
int32_t bl_layout(const char *layout_json, float *rects4, uint32_t max_leds);  // count or negative; off = four zeros
int32_t bl_layout_from_marks(const char *layout_json, const uint16_t marks[5], char *out_json, uint32_t cap); // tl,tr,br,bl,last
```
**Produces (Swift):** `struct Config: Codable, Equatable, Sendable` with nested types and the same JSON keys as Task 1; `final class Engine: Sendable` with `apply(_:) throws`, `port`, `mode`, `push(_ CVPixelBuffer)`, `test(_ [RGB]?)`, `status`, `leds`, `static layout(_:) throws -> [LEDRect?]`, `static layout(marks:base:) throws -> Config.Layout`.

Every ABI function tolerates null pointers and catches panics. A rejected config leaves the previous one active.

- [ ] Swift tests: Swift defaults and Rust defaults encode to the same JSON; default layout returns 114 rectangles; total 0 throws, and `leds` still reflects the earlier config; marks round-trip matches Task 2; a pushed red pixel buffer turns `leds` red within 500 ms with no port.
- [ ] `scripts/test.sh` fails, implement, passes.
- [ ] `scripts/build-app.sh` produces `build/Backlight.app`: `codesign --verify --strict` passes, `lipo -archs` prints `arm64`, `otool -L` lists only system libraries. App shows a menu bar icon with Quit.
- [ ] Commit `feat(app): add app bundle and engine bridge`.

### Task 7: System services

**Files:** Create `BacklightKit/{SettingsStore,ControllerFinder,Displays,ScreenCapture,HyperionConflict}.swift` and tests.

**Produces:**
```swift
struct AppSettings: Codable, Equatable { var config: Config; var displayUUID: String?; var controllerID: String?
  var portKind: PortKind; var isOn: Bool; var source: Source; var fixedColor: RGB; var setupDone: Bool }
enum PortKind: String, Codable { case apple, wch }     enum Source: String, Codable { case screen, color }
struct Controller: Identifiable, Equatable { let id: String; let ports: [PortKind: String] }
@MainActor final class SettingsStore { var settings: AppSettings; init(defaults: UserDefaults) }
@MainActor final class ControllerFinder { var onChange: (([Controller]) -> Void)?; func start() }
struct Display: Identifiable { let id: String /* UUID */; let name: String; let displayID: CGDirectDisplayID }
@MainActor final class ScreenCapture { func start(display: Display, capture: Config.Capture, onFrame: @escaping @Sendable (CVPixelBuffer) -> Void) async throws; func stop() async; var onStop: ((Error?) -> Void)? }
@MainActor enum HyperionConflict { static var isRunning: Bool; static func quit() async -> Bool }
```
Finder: IOKit matching on vendor 6790, product 29987, with arrival and removal notifications; groups `IOCalloutDevice` values under one USB device; `apple` or `wch` comes from the driver bundle id (`com.apple.DriverKit-AppleUSBCHCOM`, `cn.wch.CH34xVCPDriver`). `id` is the USB serial number, or "ch340" without one; duplicates get the location appended. Capture: BGRA, sRGB, cursor hidden, height from aspect ratio. Crop happens in the engine. `quit()` is `terminate()` on `com.hyperion-project.Hyperion`, waits 5 s, never forces.

- [ ] Store tests: round-trip; unreadable data loads defaults and copies the old bytes to `settings.backup`; missing keys take defaults.
- [ ] Finder tests on a pure grouping function: two ports on one device give one controller; two devices give two; Apple port preferred.
- [ ] Live check (reads only): the finder reports one controller with both ports on this Mac.
- [ ] Fail, implement, pass. Commit `feat(app): add settings, USB detection and capture`.

### Task 8: App model and menu bar panel

**Files:** Create `BacklightKit/AppModel.swift`, `Backlight/{MenuPanel,StripPreview}.swift`; modify `App.swift`.

**Produces:** `@MainActor @Observable final class AppModel` with `settings`, `state: AppState`, `displays`, `controllers`, `previewLEDs`, `setOn(_:)`, `update(_ change: (inout AppSettings) -> Void)`; `enum AppState: Equatable { case needsSetup, off, running, notConnected, portBusy(hyperion: Bool), displayMissing, needsPermission, failed }`; `StripPreview(rects:colors:selection:)` view.

State comes from a pure function `AppState.resolve(inputs)`, checked in this order: setup, off, controller, busy, failed; then for screen source only: permission, display. Panel is `MenuBarExtra` in window style: on/off switch, Screen/Colour segmented picker, colour picker, brightness slider, status line, Settings, Quit. Sleep, lock and quit black out the strip; wake and unlock restore it. First launch opens setup.

- [ ] Tests: one per state, plus fixed colour still `running` with permission or display missing, and an on/off change made while locked applies after unlock.
- [ ] Fail, implement, pass. Check the panel in light and dark with screenshots.
- [ ] Commit `feat(app): add menu bar panel and lifecycle`.

### Task 9: Setup window

**Files:** Create `BacklightKit/SetupModel.swift`, `Backlight/SetupWindow.swift`, tests.

**Produces:** `@MainActor @Observable final class SetupModel` with `step: Step` (`connect, lights, lineUp, permission`), `draft: AppSettings`, `answer(_: LightAnswer)`, `marks`, `finish()`, `cancel()`; `enum LightAnswer { case expected, other(BaseColor), nothing }`.

Copy, exact: "Connect your lights", "Is the strip red?" (Yes / Another colour / Nothing lit), "Is the power adapter plugged in and switched on?", "Move the lit light to this corner", "Move the light to the last one before the strip overlaps or ends", "Allow screen recording". Ports and speeds tried in order: for each speed of 1000000, 115200, 500000, 921600, 2000000: Apple port, then WCH. Marks start from the default layout. The draft is saved at the permission step so a relaunch resumes there, and is applied only by `finish()`.

- [ ] Tests: "nothing" asks about power first, then walks the exact combination order, then ends on a help message with Try Again; red shown as green and green shown as red gives order "grb"; contradictory colour answers restart the colour check; default marks produce the default layout; cancel leaves settings untouched; rerunning with overrides present asks before replacing them; relaunch resumes at permission.
- [ ] Fail, implement, pass. Walk all four steps with a simulated controller (`BACKLIGHT_FAKE_PORT=<pty>`, debug builds only). Keyboard only, then VoiceOver labels.
- [ ] Commit `feat(app): add guided setup`.

### Task 10: Settings panes

**Files:** Create `Backlight/Settings/{SettingsScene,GeneralPane,ColourPane,CapturePane,DevicePane}.swift`.

Grouped `Form` in a `Settings` scene with the five panes from the spec's table. Every field from Task 1 not covered by the layout editor has a control with the same range. Start at login uses `SMAppService.mainApp`. Changes apply live; an engine rejection shows inline text and keeps the last good value. Each pane has Restore Defaults, limited to its own fields.

- [ ] Tests: Restore Defaults on Colour leaves layout and device alone; an out-of-range value never reaches `settings`; a test enumerates `Config` JSON keys against the list of keys that have controls, so none is missing.
- [ ] Fail, implement, pass. Screenshot each pane in light and dark.
- [ ] Commit `feat(app): add settings`.

### Task 11: Layout editor

**Files:** Create `BacklightKit/LayoutEditorModel.swift`, `Backlight/LayoutEditor.swift`, tests.

**Produces:** `@MainActor @Observable final class LayoutEditorModel` with `selection: Set<Int>`, `select(_:extending:)`, `step(_:)`, `move(dh:dv:)`, `resize(edge:by:)`, `set(_ rect:for:)`, `toggleOff()`, `resetSelection()`, `resetAll()`, `undo()`, `redo()`, `changeLayout(_:) -> NeedsConfirmation`.

Diagram shows the screen with numbered regions over a dimmed live preview; selected LEDs light white on the strip through `Engine.test`, which ends when the pane closes. Arrow keys step the selection; Option-arrow nudges 0.001; Shift-click extends. A drag is one undo step. Generator fields (counts, first LED, direction, gap, depths, overlap, edge gap, corner points) sit in a disclosure group below.

- [ ] Tests: moves clamp inside 0..1 and keep size; minimum size 0.005; moving 3 selected LEDs writes exactly 3 overrides; reset removes the override; undo restores the prior state after a drag; changing `top` with overrides asks, Cancel changes nothing, Confirm clears overrides and off; changing depth keeps overrides without asking.
- [ ] Fail, implement, pass. Check dragging, keyboard-only use and VoiceOver ("Light 37, left 41.7%, top 0%").
- [ ] Commit `feat(app): add per-light layout editor`.

### Task 12: Finish and test on the real strip

**Files:** Create `app/Resources/AppIcon.icns`, `README.md`, `docs/hardware-test.md`.

- [ ] Icon; review every screen against the spec's design rules with Increase Contrast, Reduce Motion and larger text. Run the app 30 minutes on a pty: memory flat, CPU recorded next to Hyperion's.
- [ ] README: build, install to `/Applications`, setup, going back to Hyperion. Commit `docs: add readme and hardware checklist`.
- [ ] **With the user, once the strip has power.** Ask before quitting Hyperion. Record each result in `docs/hardware-test.md`:
  1. 1,000,000 baud through Apple's port. If it fails, repeat on WCH, make WCH the first port tried, and add a driver step to setup.
  2. Setup from scratch; colours right; corners aligned; the 36 overlap LEDs dark.
  3. Move one light in the editor and see it move on the strip.
  4. A film with black bars.
  5. Replug in another USB socket; sleep and wake; lock; monitor unplugged.
  6. Hyperion opened while Backlight runs: a clear message, no crash.
  7. One hour of normal use.
- [ ] Fix what fails, test first. Commit results. Leave Hyperion installed; the user decides when to remove it.
