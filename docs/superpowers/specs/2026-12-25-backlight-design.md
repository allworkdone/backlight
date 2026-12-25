# Backlight: design

Working name "Backlight". Status: approved by the user on condition of adding full light-position and
Hyperion-level settings (see "Full settings").
Labels: **[user]** = the user decided it. **[proposed]** = our call, open to correction.

## Intent

[user] Hyperion works but is "complicated to setup and really a pain", and setup
happens in a browser rather than in the application. Replace it with one app
whose setup is easy and stays inside the app.

Success: someone with the kit plugged in goes from first launch to a strip that
follows the screen without a browser, a port name, a baud rate or a config file.

## Goals (version 1)

- [user] A full replacement for Hyperion, for Adalight USB kits.
- [user] Interface follows Apple's Human Interface Guidelines.
- [proposed] In-app guided setup; menu bar control: on/off, screen sync or fixed
  colour, brightness, start at login.
- [user] Full Hyperion-level settings, so every LED position can be adjusted for
  better accuracy. Easy setup stays the default path; these are optional.
- [proposed] Films with black bars still light the strip: sampling moves inside
  the bars.
- [proposed] Reconnects by itself after replug, socket change, sleep and wake.

## Non-goals (version 1) [proposed]

Microphone input, phone/network control, other LED protocols, multiple
strips, Windows, HDR tone mapping, App Store release.

## Anti-goals

Opening a browser. Showing serial jargon in the normal path. Any network port.
Silently following the wrong display. Making anyone open the full settings to
get a working strip. Custom-drawn copies of system controls.

## Known facts

- Mac: Apple M5, macOS 27.3, Xcode 27.3. Rust stable toolchain is installed
  under `~/.rustup/toolchains/stable-aarch64-apple-darwin` (cargo is not on PATH).
- Controller: CH340, USB vendor 6790 (0x1A86), product 29987 (0x7523). It has a
  separate 5V supply, so USB can be present while the strip has no power.
- The one controller appears as two ports. `/dev/cu.usbserial-*` belongs to
  Apple's built-in driver (`com.apple.DriverKit-AppleUSBCHCOM`);
  `/dev/cu.wchusbserial*` belongs to the installed WCH driver. Checked in ioreg.
- Working settings, from `~/Downloads/CH341SER_MAC/backlight-setup/hyperion-config.json`:
  Adalight standard, 1,000,000 baud, RGB, 150 LEDs, 25 fps, linear smoothing
  150 ms, gamma 2.2, last frame rewritten every 1000 ms.
- Working layout, seen from the front, starting bottom-left, clockwise:

  | LEDs | Edge |
  |---|---|
  | 0-20 | left, bottom to top |
  | 21-56 | top, left to right |
  | 57-77 | right, top to bottom |
  | 78-113 | bottom, right to left |
  | 114-149 | overlap, kept black |

  Sample depth: 8% of height for top/bottom, 5% of width for left/right.
- The strip is on an external 2560x1440 monitor, currently disconnected.
- Hyperion 2.0.16 (`com.hyperion-project.Hyperion`) is running and competes for
  the strip.

## Approaches

Overall:

| Option | Trade-off |
|---|---|
| **A. Full replacement app (picked by user)** | One install, no browser; we own capture and colour; Adalight only |
| B. New interface over Hyperion | Keeps effects and devices; two apps to install and update |
| C. Tiny app hardcoded to this kit | Fastest; breaks when strip, monitor or layout changes |

Interface technology [proposed; replaces the earlier Tauri suggestion]:

| Option | Trade-off |
|---|---|
| **Rust engine + SwiftUI interface** | Real system controls, materials, accessibility and menu bar; a Windows version would need its own interface |
| Tauri (Rust + web view) | One interface for Mac and Windows; only imitates Apple controls |
| Rust-only native bindings | All Rust; much more code for the same screens |

## Architecture

    SwiftUI app                                Rust engine (static library)
    windows, menu bar, permission,   C ABI     Adalight frames, layout,
    USB detection, display choice,   ------->  averaging, colour, smoothing,
    ScreenCaptureKit (small frames)  <-------  serial thread, reopening the port
                                     status

- Swift owns whatever is an Apple framework; Rust owns everything from pixels to
  bytes. Rust has no UI knowledge and is testable alone.
- ABI: create/destroy, apply config, push frame (BGRA pointer, width, height,
  stride), set mode, show test pattern, read status, read current LED colours
  (for the on-screen preview). Frame data is copied before the call returns.
- Capture: chosen display, 25 fps, about 320 px wide, sRGB, cursor hidden.
- ScreenCaptureKit may send nothing while the screen is static; the engine
  repeats the last output every second.
- Layout model used by setup: LED total, the LED index at each of the four corners, and the
  last used index. The strip may start mid-edge: LEDs before the first corner
  belong to the edge that ends there, and are placed using the LED spacing of
  the complete edges. LEDs after the last used index stay black. For this kit:
  corners 0, 21, 57, 78; last used 113; total 150. The result is a list of
  rectangles, one per LED, then per-LED overrides are applied. The averaging code
  only sees that final list.
- Black bars: detect uniform near-black bands at top/bottom and left/right
  (starting threshold 5%, as in the working Hyperion config). A change must hold
  for about 2 seconds before regions move, so dark scenes do not cause jumps; a
  fully black frame never changes them.
- Colour, in Hyperion's order: mean per LED region, saturation and brightness
  gain, gamma, calibration and brightness, then smoothing, then byte order.
- Settings: one Codable value in UserDefaults. Display stored by its UUID.

## Finding the controller

The Swift side does this, since it needs Apple's IOKit arrival events, and hands
the engine a port path. Match USB vendor/product in IOKit, never the port name. Group ports by USB
device, so one controller shows once. Prefer Apple's driver port, fall back to
WCH. Several matching controllers: setup lists them and asks which one, by
flashing it. Remember the port kind and speed that the user confirmed.

## Effects

[user] wants Hyperion's effects. All 41 presets of 2.0.16 are drawn by the Rust
engine, with a speed for each and a colour where the effect has a single one.
Fire, Matrix and Lights are drawn by code in place of Hyperion's animated
images. Notify Blue and System Shutdown repeat, and the latter never shuts
anything down. Flashing effects show a caution.

## Music mode

[user] wants a music mode. [proposed] It follows the sound playing on the Mac,
recorded with the screen recording permission the app already has. Three styles:
Spectrum (bass at the bottom, treble at the top), Pulse (the strip beats with
the bass) and Level (fills with loudness). Levels adapt to the recent loudest
sound, so volume matters little. Smoothing is skipped, as it blurs the beat.
Sound is analysed in memory and never stored.

## Setup window

One fixed-size window, one task per step, Back and Continue.

    +--------------------------------------------------+
    |  Line up the lights                       3 of 4 |
    |         o-------------------------------o        |
    |         |        (your monitor)         |        |
    |         *-------------------------------o        |
    |   Move the lit light to this corner              |
    |   [ - ]  ======O=================  [ + ]         |
    |                              ( Back ) (Continue) |
    +--------------------------------------------------+

1. **Connect.** Waits for the controller and moves on when found. If Hyperion is
   running, explain the conflict and offer "Quit Hyperion" (normal quit, never
   uninstalled, never forced).
2. **Check the lights.** Strip shows red: "Is the strip red?" Yes / Another
   colour / Nothing. Nothing: try the next combination of port and speed
   (1,000,000, then 115200, 500000, 921600, 2000000), after first asking whether
   the power adapter is on. Another colour: show red, green, blue to derive byte
   order.
3. **Line up the lights.** Pick the display if more than one. Starts from the
   known layout above. For each of the four corners, move one lit LED until it
   sits on that corner. Then a fifth mark: move the light to the last LED before
   the strip overlaps itself or ends. The corners give direction and LEDs per
   edge; the fifth mark gives the unused LEDs. LED total defaults to 150 and is
   editable.
4. **Allow screen recording.** Explain why, request permission, handle the
   relaunch macOS may require and resume on this step. Finish on a live preview.

Setup can be rerun from Settings and is discarded if cancelled.

## Menu bar panel and Settings

    Backlight                      [on]
    ( Screen | Colour )
    Brightness  ----------O---
    Dell U2719D - Connected
    ---------------------------
    Settings...            Quit

Settings has five panes: General (start at login, display, run setup again),
Layout, Colour, Capture, Device.

## Full settings

[user] wants Hyperion's settings, to tune LED positions. [proposed] That means
every Hyperion 2.0.16 setting that affects this strip. Left out: network and API
servers, forwarding, remote control, effects, audio, USB video capture, and
other LED devices.

| Pane | Settings (defaults from the working config) |
|---|---|
| Layout | LEDs top/bottom/left/right 36/36/21/21; first LED position 93; reverse direction; gap length and position; sample depth 8% / 5%; overlap between neighbours; edge gap; the four corner points; LEDs to switch off; per-LED position |
| Colour | averaging: per LED mean, per LED squared mean, per LED dominant, whole screen mean; brightness; brightness compensation; gamma per channel; saturation and brightness gain; calibration of red, green, blue, cyan, magenta, yellow, white; minimum backlight level; smoothing on/off, type, time, update rate, output delay |
| Capture | frame rate, crop on each side, capture size; black bars on/off, threshold, mode, timing |
| Device | port, speed, byte order, LED total, refresh interval, minimum time between frames |

Layout editor:

    +--------------------------------------------------------+
    |  [ Layout diagram: screen with 114 numbered regions ]  |
    |      selected: LED 37      (o) lit on the strip        |
    |--------------------------------------------------------|
    |  Left 41.7%  Right 44.4%  Top 0%  Bottom 8%   [Off]    |
    |  Undo   Reset this light   Reset all                   |
    +--------------------------------------------------------+

- Click a region, or step with the arrow keys; that LED lights on the strip so
  the user can match it to the screen. Shift-click selects several.
- Drag to move, drag edges to resize, or type exact percentages. Arrow keys with
  Option nudge by 0.1%. All of it works without a mouse.
- Changes show on the strip immediately, with undo.
- Per-LED edits are stored as overrides on top of the generated layout, keyed by
  LED index. Changing LED counts, direction or corners would misplace them, so
  the app asks before discarding them. Rerunning setup asks too.
- Every pane has Restore Defaults. Values are range-checked in the engine as
  well as in the interface.

## Apple design rules

System components, SF Symbols, system font and accent colour, standard spacing;
system materials come from the components, not custom blur. Light and dark,
VoiceOver labels, full keyboard use, Reduce Motion and Increase Contrast.
Colour is never the only signal. Sentence-length plain copy; every error says
what happened and what to do.

## States

| Situation | Behaviour |
|---|---|
| Controller unplugged | "Not connected"; retry on USB arrival; no pop-ups |
| Port in use | Name Hyperion if it is running, otherwise "another app" |
| Chosen display missing | Strip off, "Display not connected"; resumes on return |
| Permission missing | Panel shows a button to System Settings; fixed colour still works |
| Quit, lock, sleep | Strip black; previous mode returns on unlock or wake |
| Crash | Strip may hold its last colour; accepted for version 1 |

## Building and distribution

Minimum macOS 26, Apple Silicon. Signed with one stable Apple Development
identity so the screen permission survives rebuilds. Not sandboxed. Version 1 is
for this Mac. Sharing it later needs a Developer ID certificate and Apple
notarization; no such certificate was found here.

## Verification

Without the strip:
- Adalight frame compared byte for byte (header `Ada`, count-1 high, low,
  checksum high ^ low ^ 0x55, then 450 bytes for 150 LEDs).
- Layout reproduces the 114 rectangles in the working config and leaves
  36 LEDs black; a strip starting mid-edge is covered too.
- Per-LED overrides: move, resize, switch off, reset, and discard on layout change.
- Each colour setting checked against hand-calculated values.
- Black bars: letterboxed, pillarboxed, dark-scene and fully black frames.
- Serial output and reconnect against a pseudo-terminal.
- On-screen strip preview and all screens in light, dark and VoiceOver.

When power returns (each needs the user watching the strip):
- **First: 1,000,000 baud through Apple's built-in driver.** Pass: no driver
  install in setup. Fail: use the WCH port, and setup gains a driver step.
- Colour order, corner alignment, replug in another socket, sleep and wake,
  Hyperion conflict, an hour of normal use.

Hyperion stays installed until all of these pass.

## Left to the builder

Project layout, build script, binding generation, exact capture size, smoothing
implementation, final wording and icon.
