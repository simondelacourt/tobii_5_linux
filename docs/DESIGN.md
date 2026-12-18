# Design and evidence

## First run

Use [Boxflat](https://github.com/Lawstorant/boxflat) as a reference for a device-focused Linux application. Start with one tracker and one supported game. Show the connection status, a live orientation preview, **Center head**, and a tracking switch. Report separately whether the device is providing frames and whether the game has connected. A waiting game should never look like a broken tracker.

Detect ETS2 in native Steam. Explain and request any necessary device or game access once. Keep the existing Steam launch options and input settings intact. If setup fails, explain which step failed and offer retry or undo. No manual port selection, prefix browsing or OpenTrack profiles in the normal flow.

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

## Proposed Rust architecture

Keep the first proof small. Split crates when tests or platform boundaries justify it.

1. A synthetic source and a live source produce timestamped samples with validity. Keep raw images and gaze coordinates out of the game interface.
2. The pose estimator produces angles in degrees. Use positive right and up internally. Convert signs once at the output boundary after verifying the game. Preserve invalid data as missing.
3. Apply centering, dead zones, smoothing and response curves once. Use elapsed time for blink handling. A separate timeout must detect a silent source even when callbacks stop.
4. Deliver poses to a game adapter. Retain the prototype's UDP format for comparisons. Investigate a minimal helper built from source inside the game's Proton environment. Verify which FreeTrack or TrackIR interface ETS2 actually consumes. Review the [OpenTrack protocol implementation](https://github.com/opentrack/opentrack/tree/master/proto-ft) and [Wine integration](https://github.com/opentrack/opentrack/tree/master/proto-wine) before selecting code to reuse.
5. GTK4 and Libadwaita present status and controls. The tracking loop must keep running when the window is minimized. Stop the helper and release USB when tracking stops.

A Rust helper compiled for Proton is an option. No separate OpenTrack application, downloaded Tobii binaries, proprietary SDK, firmware extraction or game executable modifications. Keep the known working prototype available for comparison.

## Packaging and publication

Test the [Flatpak USB portal](https://docs.flatpak.org/en/latest/sandbox-permissions.html#usb-portal) against the actual device and chosen Rust USB library. Verify permissions on a clean host. The development machine already has a device-specific udev rule. Document any unavoidable host setup and request only the access needed. Verify Steam discovery, helper installation and removal under the sandbox before promising one-click installation.

Track origin, revision, licence, modifications and redistribution evidence for code, protocols, models and assets. Review [TobiiArgus GPL terms](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/blob/deeb856d542e4c4d31bbf066462c514a71d89d0c/LICENSE) and [OpenTrack component notices](https://github.com/opentrack/opentrack/blob/master/OPENTRACK-LICENSING.txt) individually. Record uncertainties before reuse. Use [GPL-3.0-only](../LICENSE) for project-owned code and documentation. Follow the [attribution checklist](../ATTRIBUTION.md) before importing or porting material.

Process frames locally in memory. Keep diagnostics opt-in and limited to timing, validity counts and software versions. Exclude images, raw eye data, device identifiers and personal paths from issue reports.
