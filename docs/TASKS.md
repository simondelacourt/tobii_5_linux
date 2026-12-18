# Development tasks

Work in [roadmap](../ROADMAP.md) order. These are local planning references. Check off a task when the linked evidence exists. Use the [verification plan](TESTING.md) to record results. No delivery dates are assumed.

## Now

- [ ] **01 · Establish a cab baseline.** Use the current prototype with native Steam, ETS2 (227300) and Proton. Record which way the cab moves for each axis and what happens after a turn. Save a versioned test report. If the game never responds, record that failure and continue with 02.
- [ ] **02 · Drive the cab from Rust.** Generate a repeatable sequence of known angles without USB. Try a minimal source-built Proton helper with the game adapter described in the [design](DESIGN.md). Check provenance before incorporating any upstream component. Pass when the camera moves correctly in both axes with OpenTrack closed, survives a second launch and stops cleanly. Record the interface, required files and rollback steps. A moving preview alone fails this test.
- [ ] **03 · Repeat 02 from a sandbox.** Build a minimal Flatpak and reproduce the same cab movement with native Steam. Verify how the helper joins the correct Proton session, including when Steam is already open. List permissions and any manual steps. Remove the test setup and compare game settings to the baseline. If blocked, document the failing boundary before building a full UI.
- [ ] **04 · Verify infrared access.** Independent of 01–03. Follow the [current tracking analysis and two infrared paths](TRACKING.md). Inspect the built-in video interface on a second launch, then test a local in-memory frame reader with explicit camera consent. Record decoded dimensions, cadence, field of view, CPU use and whether normal USB tracking can coexist. If standard video is unavailable, assess documented vendor-stream alternatives and their provenance. A negative result is useful. Do not present advertised resolution as a successful capture.

## Next

- [ ] **05 · Choose a live input.** After 04, compare eye-origin tracking against any usable facial-landmark path using the same stationary, turning and leaning checks. Record stability, latency, tracking losses and recovery time. Document the choice, remaining limitations and rights to distribute any model.
- [ ] **06 · Connect the tracker in Rust.** Following 05, implement device discovery, permission errors, samples, disconnect and reconnect. Verify the USB path inside the Flatpak from 03. Test missing device, busy device, denied permission and unplug during tracking. No raw image or eye samples should be written to disk.
- [ ] **07 · Implement and test camera movement.** Start synthetic regression tests while 04 runs. Cover timestamped neutral, isolated spikes, sustained turns, blinks, single-eye loss, missing callbacks and recovery. Connect 06 to 03. Pass the live cab checks with no gaze contribution or second centering stage.

## Later

- [ ] **08 · Guide the driver through setup.** Once 07 works, implement the first-run flow and head calibration in [Testing](TESTING.md#guided-calibration). Provide a preview, recenter, pause, independent inversion and sensitivity. Preserve the last accepted profile on cancel or insufficient samples. Verify settings survive restart.
- [ ] **09 · Make starting and stopping predictable.** One launcher starts tracking. A second launch focuses the existing window. Verify start before and after Steam, game restart, minimize, pause and exit. A failed helper must leave a clear recovery action. Undo removes only files and settings owned by this app.
- [ ] **10 · Prepare a distributable build.** After 03 and 06–09, repeat installation, upgrade and removal on clean Bazzite. Document unavoidable prompts and limitations. Audit provenance, licence compatibility, attribution, source availability and model rights. Publish only after a separate release decision.

## Decision points

If 02 or 03 fails, keep the working OpenTrack setup available for testing and describe the exact manual step still needed. If 04 fails, proceed with eye origins only if 05 shows they meet the driving requirements. Keep additional games, full six-axis tracking and Flatpak Steam outside the first release.
