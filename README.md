# Tobii Eye Tracker 5 on Linux

The first target is Euro Truck Simulator 2 through Steam Proton. Install one Flatpak, connect the tracker, center your head and drive. Looking at the speedometer with just your eyes should leave the cab view alone.

**Planning stage.** This repository contains the plan for a Rust application. The existing [TobiiArgus](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux) prototype is a separate Zig checkout. There is no Rust release or Flatpak to install yet.

## Start here

- [Roadmap](ROADMAP.md) covers the release sequence.
- [Development tasks](docs/TASKS.md) lists dependencies and acceptance checks.
- [Design and evidence](docs/DESIGN.md) describes the two tracking approaches, game integration and packaging.
- [Current tracking analysis](docs/TRACKING.md) traces the USB data and explains the pitch limitation.
- [Verification plan](docs/TESTING.md) explains how to reproduce the tracking issues and test in the cab.

The first decision is whether a small, source-built component can deliver predictable poses to ETS2 under Proton. In parallel, establish whether the built-in infrared sensor provides usable images on Linux. Both experiments can proceed without a full settings app.

## Credits and licensing

The Linux prototype builds on the work of [Aetherall’s tobiifree](https://github.com/Aetherall/tobiifree) and [Ridoc’s TobiiArgus](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux). See [credits and source provenance](ATTRIBUTION.md) and [AI assistance](AI_USAGE.md).

This project is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Third-party materials retain their respective licences and notices.
