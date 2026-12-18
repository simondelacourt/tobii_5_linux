# Roadmap

Drive in Euro Truck Simulator 2 on Linux with a Tobii Eye Tracker 5, one Flatpak and no separate OpenTrack setup.

## Current status

The Zig prototype streams estimated head movement to OpenTrack under Proton. In-game direction, accuracy and direct delivery still need verification.

## Vision

Connect the tracker, center your head, then drive. Keep gaze optional and advanced settings out of first run.

## How to contribute

Start with the [task list](docs/TASKS.md). Use [synthetic poses](docs/TESTING.md) for regression tests and report the game, Proton and desktop versions for hardware tests.

## Timeline

### Now

- [ ] Verify the existing ETS2 cab view and establish axis directions.
- [ ] Deliver synthetic Rust poses to ETS2 without OpenTrack and prove the same path from a Flatpak.
- [ ] Check whether the tracker's built-in infrared camera can supply usable frames on Linux.

### Next

- [ ] Bring live Tobii input into Rust with documented source provenance.
- [ ] Validate neutral position, quick turns, blinks and recovery.

### Later

- [ ] Ship guided calibration, one-click tracking and reversible game setup.
- [ ] Verify a clean install on Bazzite and review redistribution rights.

### Future

Consider other games and Steam Flatpak after ETS2 works reliably.

## Out of scope

Proprietary Tobii software, game patching and Windows feature parity.

## Completed

- [x] Tested native USB capture, UDP output and simulated dropout recovery in the Zig prototype.
