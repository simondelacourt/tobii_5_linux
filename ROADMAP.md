# Roadmap

Run head tracking on Linux for flight, driving and other simulators without a separate OpenTrack setup.

## Current status

[Headway RC5](docs/releases/v0.1.0-rc.5.md) centers once at startup and uses symmetric turns by default. Guided calibration, head position and roll are optional. ETS2 accepted TrackIR output and recognized Native Tobii under Proton 11. The player confirmed [synthetic cab movement](docs/TOBII-PROBE.md#cab-movement-investigation) in Native Tobii mode. Live tracking still feels less natural than Tobii on Windows. The cause remains open.

Tracking runs on Linux. TrackIR uses a receiver DLL in the game prefix. Native Tobii currently requires a Steam launch option that starts a Rust helper under Proton. Neither path proves helper-free delivery. See the [verification record](docs/TESTING.md#validation-record).

In the development build, the tester preferred the cockpit with yaw and pitch alone. A [guided position check](docs/TRACKING.md#position-and-roll-during-turns) measured about 30 mm of lateral output during turns in either direction. Head position and roll remain experimental and off by default.

## Vision

Build the application in Rust and retire the Zig prototype once the Rust build passes the driving checks. Match the everyday feel of Tobii Extended View on Windows. Center once and use a default profile in any compatible game. Game-specific profiles are optional. Keep gaze optional and advanced settings out of first run.

## How to contribute

Start with the [task list](docs/TASKS.md). Use [synthetic poses](docs/TESTING.md) for regression tests and report the game, Proton and desktop versions for hardware tests.

## Timeline

### Now

- [ ] Refine yaw and pitch with head position and roll off. Check quick glances, small corrections and return to center in Cockpit, then repeat in a parked cab.
- [ ] Compare [Face mesh, Dual crop and Face mesh + WHENet](docs/TRACKING.md#choose-a-processor-and-strategy) on the same targets and profile. Measure response time, jitter, pitch during side glances and reach. Check whether the tester consistently prefers a strategy across sessions.
- [ ] Compare live tracking with [Windows](docs/TESTING.md#driving-benchmark) using the same seating position and targets. Check small turns, equal left and right reach, held glances, upward pitch, bobbing, blinks and recovery. Repeat across sessions without guided calibration.
- [ ] Measure face detection, raw pose stability, filtered movement and game response separately. Record aggregate frame rate, jitter, latency, tracking losses and recovery time without saving images or pose histories.
- [ ] Test confidence weighting and adaptive filtering against the current tracker. Keep changes only if they improve stability without delaying small turns or limiting reach.
- [ ] Separate game output timing from GTK rendering. Check for missed updates while resizing and minimizing.
- [ ] Recover from face loss, USB reconnects, sleep, Alt-Tab and game restarts in both modes. Keep the selected mode and center stable. Check for jumps over a two-hour drive.
- [ ] Record direction, neutral return and stop behavior for both axes from the Flatpak. Repeat with Steam already running and verify wheel controls and rollback.
- [ ] Verify first use with a real tracker and no Steam or game installed. Measure camera field of view, CPU use and USB coexistence.

### Next

- [ ] Repeat synthetic and live checks in ATS and one flight simulator. Include instrument scans, side views and flight controls.
- [ ] Complete one-click startup, automatic per-game profile selection and wheel shortcuts. Verify reversible setup for each output mode. Test calibration cancellation and persistence after reboot.

### Later

- [ ] Verify a clean Bazzite install, upgrade, removal and reboot without the Zig prototype or OpenTrack. Finish dependency, model and redistribution review.
- [ ] Rehearse a stable draft and verify the downloaded Flatpak against the hardware-tested checksum and [compatibility matrix](docs/TESTING.md#cross-game-compatibility).
- [ ] Publish on Flathub and verify installation and updates through a software center.

### Future

- [ ] Test Flatpak Steam and additional games. Evaluate delivery without a separate Proton helper.
- [ ] Evaluate translation and roll separately in a parked cab in both output modes. Repeat turns and deliberate leans across seating positions. Defer rotation compensation until measurements distinguish incidental movement from intentional leaning.

## Out of scope

Wrapping or shipping Zig components, proprietary Tobii software, game patching and exact Windows UI replication and full feature parity.

## Completed

- [x] Compare EyeChip, mesh and filtered spatial commands in a [guided local test](docs/TRACKING.md#guided-measurement).
- [x] Tested native USB capture, UDP output and simulated dropout recovery in the Zig prototype.
- [x] Capture [infrared frames](docs/TRACKING.md) and estimate live head movement in Rust with [source attribution](ATTRIBUTION.md).
- [x] Implement [guided placement, five-point head calibration and named profiles](concept/README.md#use-the-tobii-camera).
- [x] Add optional head position and roll to both receivers and test synthetic poses under Proton 11.
- [x] Implement [automatic centering](docs/TESTING.md#automatic-centering), symmetric response and switching back to saved calibration.
- [x] Verify ETS2 discovery and synthetic cab movement through Native Tobii under Proton 11.
- [x] Verify live ETS2 TrackIR movement and a successful return from Alt-Tab.
- [x] Automate [Flatpak candidate releases](.github/workflows/flatpak.yml) with checksums.
