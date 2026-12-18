# Roadmap

Drive in Euro Truck Simulator 2 and American Truck Simulator through Steam Proton with one native Linux tracking app. No separate OpenTrack setup or Windows helper.

## Current status

The Zig prototype streams estimated head movement to OpenTrack under Proton. In-game direction, accuracy and direct delivery still need verification.

## Vision

Build the application in Rust and retire the Zig prototype once the Rust build passes the driving checks. Match the everyday feel of Tobii Extended View on Windows. Center once, start either game normally and load its settings automatically. Keep gaze optional and advanced settings out of first run.

## How to contribute

Start with the [task list](docs/TASKS.md). Use [synthetic poses](docs/TESTING.md) for regression tests and report the game, Proton and desktop versions for hardware tests.

## Timeline

### Now

- [ ] Establish a cab baseline in ETS2 first, then repeat in ATS.
- [ ] Drive both cab cameras from a native Rust process with synthetic inputs. Repeat from a Flatpak without OpenTrack or any tracker process under Proton.
- [ ] Check whether the tracker's built-in infrared camera can supply usable frames on Linux.

### Next

- [ ] Bring live Tobii input into Rust with documented source provenance.
- [ ] Compare mirror checks, dashboard glances, blinks and recovery against the Windows driving benchmark in each game.

### Later

- [ ] Ship guided calibration, one-click tracking and reversible game setup.
- [ ] Build and test without Zig, verify a clean install on Bazzite and review redistribution rights.
- [ ] Automate [Flatpak releases](docs/RELEASING.md) and verify the stable download in both games.

- [ ] Publish on Flathub and verify installation and updates through a software center.

### Future

Consider other games and Steam Flatpak after both games pass.

## Out of scope

Wrapping or shipping Zig components, proprietary Tobii software, game patching and exact Windows UI replication and full feature parity.

## Completed

- [x] Tested native USB capture, UDP output and simulated dropout recovery in the Zig prototype.
