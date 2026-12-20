# Development tasks

Work in [roadmap](../ROADMAP.md) order. These are local planning references. Check off a task when the linked evidence exists. Use the [verification plan](TESTING.md) to record results. No delivery dates are assumed.

Checklists below cover full acceptance, including hardware and cross-game checks. See the [validation record](TESTING.md#validation-record) for partial results.

## Now

- [ ] **Native Tobii output.** [ETS2 owns a connection to port 4455](TOBII.md#ets2-process-match). The [Rust provider](TOBII.md#rust-provider-experiment) passed disposable Proton tests. ETS2 recognized the device and [moved the cab](TOBII-PROBE.md#cab-movement-investigation). Repeat with live input across restarts. Compare tracking quality against the current Rust pipeline. Keep this independent of TrackIR setup.

- [ ] **00 · Establish a Rust build.** The root workspace contains the motion library and replay example. Verify the replay command in a clean build. Run the first tests in a clean environment without Zig or a prototype checkout. Apply the [implementation policy](DESIGN.md#implementation-policy) to each dependency.

- [ ] **01 · Establish a cab baseline.** Record the existing ETS2 (227300) prototype as a comparison. Check ETS2 and ATS (270880) separately through Proton with native Steam. Mark unavailable games untested. Record which way the cab moves for each axis and what happens after a turn. Save a versioned test report. If the game never responds, record that failure and continue with 02.
- [ ] **02 · Drive the cab from Rust.** Generate a repeatable sequence of known angles without USB. Test the [two current output modes](../concept/README.md#game-output) separately. Keep the joystick experiment as a comparison. Check provenance before incorporating any upstream component. Pass separately in ETS2, ATS and a flight simulator when both axes control absolute camera angles, the view returns to neutral, and restart and stop work with only the optional source-built receiver inside the game and no separate Windows tracker. Record the interface, required files and rollback steps. A moving preview alone fails this test.
- [ ] **03 · Repeat 02 from a sandbox.** Build a minimal Flatpak and reproduce the same cab movement with native Steam. Verify virtual input access, game detection and wheel coexistence per game, including when Steam is already open. List permissions and any manual steps. Remove the test setup and compare game settings to the baseline. If blocked, document the failing boundary before building a full UI.
- [ ] **04 · Verify infrared access.** [In-band capture and detection measured](TRACKING.md). Field of view, CPU use and coexistence checks remain open. Independent of 01–03. Follow the [current tracking analysis and two infrared paths](TRACKING.md). Inspect the built-in video interface on a second launch, then test a local in-memory Rust frame reader with explicit camera consent. Record decoded dimensions, cadence, field of view, CPU use and whether normal USB tracking can coexist. If standard video is unavailable, assess documented vendor-stream alternatives and their provenance. A negative result is useful. Do not present advertised resolution as a successful capture.

## Next

- [ ] **05 · Choose a live input.** After 04, compare eye-origin tracking against any usable facial-landmark path using the same stationary, turning and leaning checks. Record stability, latency, tracking losses and recovery time. Document the choice, remaining limitations and rights to distribute any model.
- [ ] **06 · Connect the tracker in Rust.** Following 05, implement the USB handshake, stream subscription, packet decoding, device discovery, permission errors, samples, disconnect and reconnect. Verify the USB path inside the Flatpak from 03. Test missing device, busy device, denied permission and unplug during tracking. No raw image or eye samples should be written to disk.
- [ ] **07 · Implement and test camera movement.** Start synthetic regression tests while 04 runs. Cover timestamped neutral, isolated spikes, sustained turns, blinks, single-eye loss, missing callbacks and recovery. Connect 06 to 03. Pass the [driving benchmark](TESTING.md#driving-benchmark) in each game with no gaze contribution or second centering stage.

## Later

- [ ] **08 · Guide the driver through setup.** Validate the existing guided head calibration and complete the first-run flow described in [Testing](TESTING.md#guided-calibration). Provide a preview, wheel-bindable recenter and pause, independent inversion and sensitivity. Automatically restore each game’s settings. Preserve the last accepted profile on cancel or insufficient samples. Verify settings survive restart.
- [ ] **09 · Make starting and stopping predictable.** One launcher starts tracking. A second launch focuses the existing window. Verify start before and after Steam, game restart, minimize, pause and exit. A missing virtual input device must leave a clear recovery action. Undo removes only files and settings owned by this app.
- [ ] **10 · Prepare a distributable build.** Run the [Rust build checks](TESTING.md#rust-build-checks). After 03 and 06–09, repeat installation, upgrade and removal on clean Bazzite. Document unavoidable prompts and limitations. Audit provenance, licence compatibility, attribution, source availability and model rights. Publish only after a separate release decision.

- [ ] **11 · Retire the prototype.** After 10, demonstrate USB capture, centering, recovery and in-game movement with the prototype stopped and unavailable. Switch the launcher to the Rust build and verify it after reboot. Keep the existing installation available for rollback until the replacement is accepted.

- [ ] **12 · Automate Flatpak releases.** The [workflow](../.github/workflows/flatpak.yml) has shipped release candidates. Follow the [release process](RELEASING.md). Rehearse a candidate and a stable draft. Verify that mismatched versions fail, PRs cannot publish, and the final download matches the hardware-tested checksum. Complete 10 before publishing stable.

- [ ] **13 · Deliver through Flathub.** Start [readiness checks](RELEASING.md#flathub-readiness) during 03. After 10 and 12, complete human submission and verify the published install. On the first update, verify preserved settings and game compatibility. Record the listing URL and supported architectures.

## Decision points

If 02 or 03 fails, record the failure per game and investigate another native output. Use OpenTrack only for baseline comparisons. If 04 fails, proceed with eye origins only if 05 shows they meet the driving requirements. Verify [cross-game behavior](TESTING.md#cross-game-compatibility) before claiming support. Track full six-axis support and Flatpak Steam separately.
