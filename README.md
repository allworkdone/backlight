# Backlight

A Mac menu bar app that makes an Adalight LED strip behind your monitor follow
the screen, the music playing on the Mac, an effect or one colour. The engine is Rust; the interface is SwiftUI.

## Build and run

Needs macOS 26 or later on Apple Silicon, Xcode and Rust.

    scripts/build-app.sh        # builds build/Backlight.app
    open build/Backlight.app
    scripts/make-dmg.sh         # builds and packs build/Backlight-<version>.dmg to share
    scripts/test.sh             # runs every test
    cd engine && cargo run --release --example bench   # speed of the engine

Setup opens on first launch: connect, check the lights, line up the corners,
allow screen recording. To keep the app, drag it to Applications.

## Windows (experimental)

`windows/` is the same app for Windows 10 and 11 on 64-bit PCs: the same engine,
effects, music mode, layout editor and settings, with an interface in Slint. It
has been checked on GitHub's Windows machines, not yet with a real strip.

    pwsh windows/build.ps1      # on Windows, with Rust, Python and Inno Setup 6
    cd windows && cargo test    # its logic also runs on a Mac, without real ports

`gh workflow run windows.yml --ref <branch>` tests it on a Windows machine and
leaves the installer and pictures of every page with the run. The installer is
not signed, so Windows warns about it: More info, Run anyway. If something does
not work, General, Save Report writes down what is needed to find out why.

## Releasing

1. Raise both version numbers in `app/Resources/Info.plist` and push to `main`.
2. On GitHub: Actions, Release, Run workflow. Or `gh workflow run release.yml`.

It builds and tries the Windows installer on a GitHub machine, runs the tests and
builds the disk image on the Mac, and publishes both as a release tagged
`v<version>`. Nothing runs on a push. The job runs on a self-hosted runner, so
that Mac has to be awake and logged in. Workflows from outside pull requests wait
for approval: read the changes first, because approving runs their code on it.

The app looks for a new release once a day and offers it in the menu bar panel.
It only installs apps signed with the Backlight Release certificate, kept in
`~/Library/Application Support/Backlight Signing`. Back that folder up and keep
it private. Without it, copies already out there can no longer be updated.

## Hyperion

Only one app can use the strip at a time. Setup offers to quit Hyperion and
never removes it. To go back, quit Backlight and open Hyperion.

## Developing without a strip

    scripts/build-app.sh debug

In debug builds `BACKLIGHT_FAKE_PORT=<pseudo-terminal>` stands in for the
controller, and `BACKLIGHT_SHOTS=<folder>` draws every screen to image files.
