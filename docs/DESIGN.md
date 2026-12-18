# Design and evidence

## First run

Use [Boxflat](https://github.com/Lawstorant/boxflat) as a reference for a device-focused Linux application. Start with the tracker and a default movement profile. Setup, calibration and preview must work without Steam or a selected game. Show the connection status, a live orientation preview, **Center head**, and a tracking switch. Report separately whether the device is providing frames and whether the game is running. Distinguish availability of the input device from confirmed camera movement. A waiting game should never look like a broken tracker.

Keep game detection optional. Treat flight simulators, ETS2 (227300) and ATS (270880) as compatibility tests. Support a default output with no game identifier and optional profile associations. Remember each game’s sensitivity and bindings. Load the matching profile on launch and restore it after a game restart. Explain and request any necessary device or game access once. Keep the existing Steam launch options and input settings intact. If setup fails, explain which step failed and offer retry or undo. No manual port selection, prefix browsing or OpenTrack profiles in the normal flow.

## What we know

| Evidence | Implication |
| --- | --- |
| The local Zig prototype is based on [TobiiArgus at deeb856](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/tree/deeb856d542e4c4d31bbf066462c514a71d89d0c) with local changes. | Reproduce observations against the local build. Its two-axis filter and guided centering differ from upstream. |
| The tracker opened over USB and emitted eye positions. The bridge sent six little-endian doubles via UDP, with only yaw and pitch active. | We have a working reference input and transport. A listening OpenTrack process alone does not demonstrate cab movement. |
| The front-facing OpenTrack preview appeared reversed. | Establish signs in the cab before changing defaults. |
| A three-second sample had 76 frames with both eyes, 10 with one, and 14 with neither. | Test partial loss and reacquisition explicitly. This short sample does not establish a typical dropout rate. |
| The original filter held a simulated turn at −106° after the input returned to center. The modified replay ended at 0°. | Keep the failure sequence as a regression case. Test full USB silence separately. |

## Where head movement comes from

Tobii [lists an 850 nm near-infrared sensor, a CPU and a convolutional neural network](https://help.tobii.com/hc/en-us/articles/360012483818-Specifications-for-Eye-Tracker-5). Its [head tracking explanation](https://help.tobii.com/hc/en-us/articles/360019437578-Technology-behind-head-tracking) describes detecting facial points. This supports investigating facial landmarks. It does not identify which USB stream the Windows application uses.

On the test machine, USB device `2104:0313` exposed vendor interface 0, video control interface 1 and video streaming interface 2. The UVC 1.10 descriptors advertised 642 × 480 at about 24 frames/s (interval 416667 in 100 ns units), format GUID `e39e1ba2-1599-3248-8728-e1b25923a611`. Neither video interface had a bound driver. No Tobii video node was visible. Only descriptors were inspected. Pixel format, usable frame rate and whether this stream shows enough of the face remain open questions.

Compare two inputs using the same scripted movements.

- **Eye origins.** Estimate yaw from the depth difference between eyes and pitch from vertical movement relative to a neck model. Leaning or changing seat height can look like pitch. Gaze steering stays off.
- **Infrared frames.** First establish lawful, repeatable access on Linux. Assess field of view, timing, face visibility, model licensing and CPU cost. A vendor stream and the advertised UVC stream may differ. Never silently substitute the user's general webcam.

Select the simplest input that passes the cab checks. If neither passes, document the failure before committing to a tracking library.

## Native Linux game integration

See the [Proton interface investigation](PROTON.md) for the two launch checks and what the game actually loaded.

Keep tracking, the UI and pose generation native on Linux. For games that poll a Windows interface under Proton, experiment with a small open-source [Rust receiver DLL](../bridge/README.md) built from source. The game loads it in process. No separate Windows tracker should run. Keep the synthetic Windows test client out of release packages. Require explicit opt-in, backup and undo before changing a game prefix.

Keep the tracker and pose model independent of game IDs. Expose output capabilities by protocol and supported axes. Evaluate native UDP delivery to games that accept compatible poses directly. An [optional joystick probe](../joystick/README.md) exposes two absolute axes via [Linux uinput](https://docs.kernel.org/input/uinput.html). Check that Steam and Proton expose it consistently to each game. Prefer in-game camera bindings. If they cannot express absolute head rotation, investigate [SCS input mappings](https://modding.scssoft.com/wiki/Documentation/Engine/Advanced_input_configuration) with explicit opt-in, backup and undo. Never replace a complete controls profile. Reading or updating a game-owned configuration file is separate from installing code into the prefix.

This route is unproven. Check axis centering, Steam Input interference, controller order, wheel and pedal coexistence, and sandbox permissions. Access to the tracker does not grant virtual input access. If the route needs broad permissions or cannot preserve absolute camera movement, document the blocker and evaluate another native interface before promising compatibility. Do not silently introduce a Proton helper.

## Windows experience reference

Use [Tobii’s ETS2 settings guide](https://help.tobii.com/hc/en-us/articles/360007831254-Euro-Truck-Simulator-2) and [shared ETS2 and ATS release notes](https://help.tobii.com/hc/en-us/articles/360003707317-Patch-notes-for-ETS2-and-ATS) as behavioral references. The goal is predictable driving with minimal setup. Access to the games’ proprietary Tobii menus is unverified and unnecessary for the first release.

Start with head-only operation. Guide the driver through neutral position and comfortable left, right, up and down turns. Provide a small stable zone near center, progressive rotation toward the mirrors and a comfortable limit. Let drivers adjust horizontal and vertical sensitivity independently. Put curve parameters behind advanced controls. Expose pause and recenter on assignable wheel buttons or keys without taking over steering controls. Keep optional gaze calibration separate.

## Implementation policy

Use Rust for all project-owned executable code, including research probes, replay tools, USB transport, protocol decoding, pose estimation, calibration, settings, Steam discovery, the UI and the Linux input adapter. Use Cargo for builds and tests. Keep packaging and desktop metadata declarative.

- Prefer Rust libraries. Use Rust bindings for platform facilities such as GTK4, Libadwaita and Windows APIs. Isolate unsafe calls at the boundary.
- If a native dependency is needed, document its purpose, licence, packaging cost and the Rust alternatives considered. Apply this review to inference runtimes as well. Keep model assets and their licences separate from the inference code.
- Exclude Zig from the toolchain, dependencies, tests and shipped artifacts. This includes precompiled libraries, WebAssembly, build scripts and background services. A Rust wrapper around the current driver would still require Zig-produced code.
- Use the prototype as optional evidence. Generate test inputs in Rust and verify behavior against hardware and the game. Preserve attribution and review licences for any derived work, regardless of language.

## Proposed Rust architecture

Keep the first proof small. Split crates when tests or platform boundaries justify it.

1. A synthetic source and a live source produce timestamped samples with validity. Keep raw images and gaze coordinates out of the game interface.
2. The pose estimator produces angles in degrees. Use positive right and up internally. Convert signs once at the output boundary after verifying the game. Preserve invalid data as missing.
3. Apply centering, dead zones, smoothing and response curves once. Use elapsed time for blink handling. A separate timeout must detect a silent source even when callbacks stop.
4. Send camera movement through a native Linux output adapter. Keep UDP as an optional diagnostic path. Validate the game boundary below before selecting the release adapter.
5. Rust bindings for GTK4 and Libadwaita present status and controls. The tracking loop must keep running when the window is minimized. Return to neutral and release virtual input and USB when tracking stops.

No separate OpenTrack application, downloaded Tobii binaries, proprietary SDK, firmware extraction or game executable modifications. Keep the known working prototype available for comparison.

## Packaging and publication

Test the [Flatpak USB portal](https://docs.flatpak.org/en/latest/sandbox-permissions.html#usb-portal) against the actual device and chosen Rust USB library. Verify permissions on a clean host. The development machine already has a device-specific udev rule. Document any unavoidable host setup and request only the access needed. Verify Steam discovery, input creation and removal under the sandbox before promising one-click installation.

Track origin, revision, licence, modifications and redistribution evidence for code, protocols, models and assets. Review [TobiiArgus GPL terms](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/blob/deeb856d542e4c4d31bbf066462c514a71d89d0c/LICENSE) and [OpenTrack component notices](https://github.com/opentrack/opentrack/blob/master/OPENTRACK-LICENSING.txt) individually. Record uncertainties before reuse. Use [GPL-3.0-only](../LICENSE) for project-owned code and documentation. Follow the [attribution checklist](../ATTRIBUTION.md) before importing or porting material.

Process frames locally in memory. Keep diagnostics opt-in and limited to timing, validity counts and software versions. Exclude images, raw eye data, device identifiers and personal paths from issue reports.
