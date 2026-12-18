# Tobii Eye Tracker 5 on Linux

A native Linux head-tracking utility for flight, racing, driving and other simulators. Connect a Tobii Eye Tracker 5, center your head and tune movement once. The default profile works independently of game discovery.

**Design stage.** Try the [Rust and GTK4 concept](concept/README.md) with simulated input. The [optional Linux joystick probe](joystick/README.md) emits synthetic motion. Live tracking and in-game camera movement remain unverified. The [TobiiArgus](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux) prototype is a separate Zig checkout.

Keep the familiar movement of Tobii Extended View on Windows as a reference. Test native output across a flight simulator, Euro Truck Simulator 2 (ETS2) and American Truck Simulator (ATS). Games may run through Proton. The tracker stays on Linux. See the [compatibility checks](docs/TESTING.md#cross-game-compatibility).

Flathub is the planned home for installation and updates. GitHub will carry test builds and fallback downloads.

## Proton bridge experiment

The [Rust bridge](bridge/README.md) delivered synthetic yaw and pitch to a test client under Proton without OpenTrack. The sender runs on Linux. Only a source-built receiver DLL runs inside the client. No game installation is available yet.

## Test camera movement

Run `cargo test --locked` from the repository root to test the Rust movement library. Run `cargo run --locked --example replay` for an 18-second sequence of camera commands printed as CSV. This needs no GTK, tracker or game.

## Rust first

Write the driver, tracking engine, calibration, desktop app and Linux game output in Rust. The project must build, test, package and run without Zig or TobiiArgus. The old prototype remains available for optional comparisons. See the [implementation policy](docs/DESIGN.md#implementation-policy).

## Start here

- [Roadmap](ROADMAP.md) covers the release sequence.
- [Development tasks](docs/TASKS.md) lists dependencies and acceptance checks.
- [Design and evidence](docs/DESIGN.md) describes the two tracking approaches, game integration and packaging.
- [Current tracking analysis](docs/TRACKING.md) traces the USB data and explains the pitch limitation.
- [Verification plan](docs/TESTING.md) explains how to reproduce the tracking issues and test in the cab.
- [Release process](docs/RELEASING.md) covers test builds, prereleases and stable Flatpak downloads.

The first decision is whether native Linux input can deliver predictable camera motion across simulator genres. In parallel, establish whether the built-in infrared sensor provides usable images on Linux. Both experiments can proceed without a full settings app.

## Credits and licensing

The Linux prototype builds on the work of [Aetherall’s tobiifree](https://github.com/Aetherall/tobiifree) and [Ridoc’s TobiiArgus](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux). See [credits and source provenance](ATTRIBUTION.md) and [AI assistance](AI_USAGE.md).

This project is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Third-party materials retain their respective licences and notices.
