# Backlight

A Mac menu bar app that makes an Adalight LED strip behind your monitor follow
the screen, the music playing on the Mac, an effect or one colour. The engine is Rust; the interface is SwiftUI.

## Build and run

Needs macOS 26 or later on Apple Silicon, Xcode and Rust.

    scripts/build-app.sh        # builds build/Backlight.app
    open build/Backlight.app
    scripts/make-dmg.sh         # packs it into build/Backlight-<version>.dmg to share
    scripts/test.sh             # runs every test
    cd engine && cargo run --release --example bench   # speed of the engine

Setup opens on first launch: connect, check the lights, line up the corners,
allow screen recording. To keep the app, drag it to Applications.

## Hyperion

Only one app can use the strip at a time. Setup offers to quit Hyperion and
never removes it. To go back, quit Backlight and open Hyperion.

## Developing without a strip

    scripts/build-app.sh debug

In debug builds `BACKLIGHT_FAKE_PORT=<pseudo-terminal>` stands in for the
controller, and `BACKLIGHT_SHOTS=<folder>` draws every screen to image files.
