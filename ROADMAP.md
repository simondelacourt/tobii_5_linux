# Roadmap

Provide one native Linux head tracker for flight, driving and other simulators. No separate OpenTrack setup or Windows helper.

## Current status

The [Rust receiver](bridge/README.md) passed synthetic tests in an isolated Proton client. The Rust preview and synthetic command sequence share a camera pose format. The GTK app now reads infrared frames directly in Rust and estimates yaw and pitch. In-game direction, accuracy and direct delivery still need verification.

## Vision

Build the application in Rust and retire the Zig prototype once the Rust build passes the driving checks. Match the everyday feel of Tobii Extended View on Windows. Center once and use a default profile in any compatible game. Game-specific profiles are optional. Keep gaze optional and advanced settings out of first run.

## How to contribute

Start with the [task list](docs/TASKS.md). Use [synthetic poses](docs/TESTING.md) for regression tests and report the game, Proton and desktop versions for hardware tests.

## Timeline

### Now

- [x] [Match a local connection to ETS2 under Proton](docs/TOBII.md#ets2-process-match).
- [ ] Verify [built-in Tobii discovery](docs/TOBII.md) under Proton while preserving the existing 3D tracking pipeline.

- [ ] Test the [general-purpose concept](concept/README.md) without a game installed. Establish baselines in a flight simulator, ETS2 and ATS.
- [ ] Drive cockpit and cab cameras from a native Rust process with synthetic inputs. Repeat from a Flatpak without OpenTrack or any tracker process under Proton.
- [x] Check whether the tracker's built-in infrared camera can supply usable frames on Linux.

### Next

- [x] Bring live Tobii input into Rust with documented source provenance.
- [ ] Compare mirror checks, dashboard glances, blinks and recovery against the Windows driving benchmark in the trucking tests. Check instrument scans and side views in a flight simulator.

### Later

- [ ] Ship guided calibration, one-click tracking and reversible game setup.
- [ ] Build and test without Zig, verify a clean install on Bazzite and review redistribution rights.
- [ ] Automate [Flatpak releases](docs/RELEASING.md) and verify the stable download across the compatibility matrix.

- [ ] Publish on Flathub and verify installation and updates through a software center.

### Future

Expand verified output support and test Flatpak Steam.

## Out of scope

Wrapping or shipping Zig components, proprietary Tobii software, game patching and exact Windows UI replication and full feature parity.

## Completed

- [x] Tested native USB capture, UDP output and simulated dropout recovery in the Zig prototype.
