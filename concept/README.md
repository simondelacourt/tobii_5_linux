# Headway

Run `cargo run --locked --manifest-path concept/Cargo.toml` from the repository root with Rust, pkg-config, glib-compile-resources and the GTK4 and GStreamer base development libraries installed.

## Find your controls

- **Tracking** shows your head movement. Choose a profile, try **Cockpit**, or use **Game output** to set up TrackIR or Native Tobii.
- **Movement** keeps the preview visible while you adjust sensitivity and smoothing. Open **Advanced movement** for dead zone, response curve, axis inversion and optional head position and roll.
- **Settings** shows your processor, [tracking strategy](../docs/TRACKING.md#choose-a-processor-and-strategy), optional support camera, calibration and diagnostics. Stop the tracker to switch processors or strategies. Changes save automatically. The optional Vulkan worker is included in Flatpak builds.

## Try a profile in the cockpit

Choose **Cockpit** to open a fullscreen parked cab. Choose **Start preview** and face forward, or drag to explore while tracking is off. Check the center stripe against the road, glance toward each mirror, glance down at the gauges and return to neutral. Press **R** or choose **Recenter** in the cockpit, then look straight ahead. With infrared tracking Headway gives you time to look away from the toolbar before collecting 12 steady frames. Wait for **Centered**. If tracking is unstable, the previous reference stays active. The new reference applies to game output too. Press **Esc** to return to the sliders. A preview started here stays local until you choose **Start tracking**. Choose **Stop preview** to release the tracker.

The preview follows the selected mode and profile, including inversion, smoothing and optional tilt and lean. **View ×1** cycles through 1×, 2×, 4×, 6× and 8× angle amplification for the preview only. The readout shows unamplified first-person angles in degrees, positive right and up. GTK scales the 3D scene from at most 1600 × 900 pixels to fill the screen. The controls use the desktop resolution. Games can add their own gain, filtering and rendering delay. Cockpit requires no game setup and leaves the current output state alone.

## Use the controls

Choose **Start tracking** to start the camera and game output together. Headway sends movement once it has a centered pose. **Pause** keeps the camera connected. **Stop tracking** stops output and releases the camera.

Start with **Default profile** and automatic centering. Park in a game and try one comfortable turn, then hold still.

- If the view goes too far, reduce **Left / right** or **Up / down**. With the infrared tracker, Native Tobii scales horizontal sensitivity to leave room for the game's own multiplier. At 60%, a full calibrated turn sends about 33° yaw in Native Tobii and 69° in TrackIR. The final in-game angle depends on game settings. Pitch uses the same range in both modes.
- If the view reaches the right spot too quickly, increase **Smoothing**. It reduces shake and limits turn speed for the infrared tracker. Quick left and right glances raise the horizontal speed limit after two consistent movements. A brief prediction helps the view catch up and can cause a small overshoot. The infrared path now applies one smoothing pass after limiting turn speed. Zero disables both output filters. Face recovery still eases in.
- If small glances move the view too much, increase **Response curve**. It keeps full calibrated reach. Native Tobii applies half the curve strength to horizontal camera movement so the game can apply its own response.

Use **Save as…** to keep your settings. Existing slider values are preserved. The new Native Tobii yaw response also applies to saved profiles. External UDP input keeps its previous mapping and smoothing.

For camera tracking, choose **Recenter** at any time while tracking is active. Look forward and hold still. Headway waits 450 ms, then accepts 12 fresh, steady frames and shows **Centered**. If your face goes out of view, collection resumes with a fresh set when you return. The previous center stays active until the new one is accepted. Choose **Cancel** to keep it. Pausing, stopping or closing Cockpit cancels a pending request. This only changes your center for the current session.

## Use the Tobii camera

Live tracking requires libusb, permission to access USB device 2104:0313 and Linux ONNX Runtime with API 24 (tested with 1.26). Set `ORT_DYLIB_PATH` if the loader cannot find `libonnxruntime.so.1`. Close other tracker apps first.

Face forward and select **Start tracking**. Hold still while Headway centers, then launch the game. Headway sets neutral once from 12 steady camera frames. Each axis uses its own angle relative to that center, with equal response to left and right turns. The center stays fixed through long glances and tracking interruptions. If the bar is far off center, hold still and use **Recenter**. **Show IR** displays the enhanced image locally. The app keeps frames in memory.

### Compare the two eye estimates

Choose **Show IR** and face forward for a moment. Teal crosses mark the centers of your eye openings estimated from the infrared image. Amber rings show the projected 3D eye centers reported by the tracker. A missing ring means no valid point was available for that eye. **Realign** resets only the overlay.

Choose **Compare 10 s** and turn slowly. The result shows how often each source found both eyes, how many preview frames had both sources, and the mean separation in original image pixels on those frames. The report also counts runs of missing EyeChip pairs and shows how often IR could cover them. Short gaps contain one or two missing preview frames with valid pairs on both sides at most 100 ms apart. No missing positions are filled in. The alignment is approximate. No eye coordinates or images are saved and the comparison does not control the game. If the display area is reset, the device may need display setup before it reports eyes.

### Optional support camera

Stop tracking and open **Settings → Support camera → Find cameras…**. Allow camera access, select your webcam, then start tracking. Sit facing forward for a moment while the two views align. Check **Settings** for the camera status. Choose **Off** to return to Tobii alone. The choice saves automatically.

The webcam runs during tracking and preview, including while output is paused. Stop tracking to release both cameras. Video stays in memory. A separate CPU face mesh processes the webcam even when the Tobii model uses a GPU. Native builds need the desktop camera portal, PipeWire and GStreamer’s PipeWire, video conversion and decoding plugins.

This experimental option blends up to 30% of the aligned webcam estimate into yaw and pitch. It ignores webcam frames at least 75 ms old and differences of 3° or more. Tobii still determines whether a face is present, the center, calibration ranges, roll and head position. If the webcam disconnects, Tobii continues alone. Restart tracking to retry. If you move the camera to another USB port, find and select it again.

### Optional guided calibration

To restore your previous center and custom ranges, select **Settings → Centering → Use saved calibration** while tracking is stopped. Existing calibration files from RC4 and earlier stay on disk and start disabled. Saving a new calibration enables it. Turning the option off starts fresh automatic centering without deleting measurements or changing your sensitivity profile.

1. Move the app to the display above the bar.
2. With tracking stopped, open **Settings → Centering** and select **Calibrate**. This starts a local preview. Drag the lines to the two marks on the bar. The midpoint shows horizontal offset as a percentage of the screen width. Select **Continue** to save the alignment immediately. Headway restores these marks even if you cancel the remaining steps.
3. Turn your head comfortably toward each dot. When the dot fills in green and the prompt says **Ready**, press and release Space. For the upper dot, lift your chin only slightly. If the tracker loses sight of your face, lower your chin a little and wait for the dot to fill again. Keep the dot in sight. Short, steady nods count. Near center, equal upward and downward movements have equal sensitivity. For very short calibrations, reaching full pitch may take a larger nod than the one used during calibration. Headway limits how much it amplifies them and compensates for a consistent chin dip on turns. The five measurements set neutral and individual ranges for left, right, up and down. Escape cancels. The marks are visual guides. They cannot establish the camera tilt or distance.
4. Use **Back** to redo the previous point during capture. After the fifth point, review the result. If the measurements disagree, Headway suggests a point to repeat. Choose any point and select **Retake** to replace only that measurement. Select **Save calibration** when ready. If the range check fails, you can instead select **Save center only** to keep your previous ranges or use the defaults on first setup. Escape or **Cancel** keeps your last saved head center and movement ranges.
5. Verify turns in the preview. **Recenter** changes neutral for this session. Repeat calibration after moving the bar or switching displays. Each strategy has its own calibration shared across profiles and displays. Face mesh uses `$XDG_CONFIG_HOME/head-tracking-concept/placement-mesh.ini`.

The 3D estimator ignores the old five-point detector’s `placement.ini` file. Rejected measurements do not overwrite saved movement ranges.

For an external source, explicitly set `HEAD_MOTION_INPUT_PORT` to a free localhost UDP port. The optional input accepts six little-endian doubles with yaw and pitch in degrees at positions four and five.

## Game output

Under **Game output**, open the current mode and choose **TrackIR** or **Native Tobii (experimental)**. Headway remembers the selection. The selector is locked while sending or paused. To switch, select **Stop tracking**, choose the new mode and select **Start tracking**.

### FlightGear

Choose **Tracking → Game output → FlightGear**. Open **FlightGear setup…** to export the Headway add-on. In the FlightGear launcher, add the exported Headway folder under Add-ons and paste the following line in Settings → Additional Settings.

```text
--generic=socket,in,120,127.0.0.1,5548,udp,headway
```

With Flatpak FlightGear the folder must be visible to the simulator. The [local test instructions](../flightgear/README.md) include a read-only launch option. The add-on moves the pilot view relative to its current seat and releases it after a short gap. Output is one-way. To remove it, disable the add-on and remove the argument. No Proton helper is needed.

### Head position and roll

Under **Movement → Advanced movement**, enable **Cockpit lean** to try leaning sideways, lifting your head and moving closer to the screen. **Head roll** enables tilt separately. Both switches default to off and apply across profiles. Sit normally for the first few frames. Use **Recenter** if you change position. Check the preview and estimated millimetres before driving. The reference resets each session. External UDP input remains yaw and pitch only.

At centering, Headway prefers the midpoint of both eyes from EyeChip for head position when enough recent pairs are valid. Brief losses hold position, then a longer loss eases it toward neutral. If eye data is insufficient at centering, Headway uses the infrared face model for sideways and vertical lean and keeps forward/back movement neutral. Recenter to choose the source again. Rotation always comes from the infrared image. No gaze point is sent. The values are approximate. The neutral zone expands during turns and nods to reduce unwanted seat movement. This can reduce sensitivity to simultaneous leans.

For Native Tobii, start tracking before launching the game so it loads the current helper. For TrackIR, update the receiver with the game closed. Older receivers only understand yaw and pitch. In ETS2’s Eye Tracking configuration, enable head position and choose a nonzero roll strength if you want tilt. Use the game’s Reset Head binding if the cab needs centering.

### Native Tobii

Use this mode with a game that integrates Tobii directly. Synthetic cab movement was verified in ETS2 under Proton 11. The physical tracker and ATS still need end-to-end testing.

1. Select **Native Tobii (experimental)** and **Steam setup…**.
2. Select **Copy Steam launch option**. Paste it under the game’s **Properties → General → Launch Options** in Steam. If you already have options, preserve them and put the generated assignment before `%command%`.
3. Place Headway on the display where the game will run. Select **Start tracking**, then launch the game.
4. To go back to TrackIR, remove the Native Tobii assignment from the game’s Steam launch options and select **TrackIR** in Headway.

Native Tobii uses TCP 4455 for loopback discovery and UDP 45872 for head poses. The Steam launch option starts Headway’s source-built helper in the game’s Proton session. The connection uses the Tobii DLL bundled with the game. Headway does not edit the game’s registry, settings or controls for this mode. Native Tobii support with Steam installed as a Flatpak still needs testing.

### TrackIR

Development Flatpaks with **Set up game…** include a source-built receiver for 64-bit Proton games that use TrackIR. The published v0.1.0-rc.1 bundle does not include it. For a native source build, [build the receiver](../bridge/README.md) first.

1. Launch the game with Proton once, then exit normally. Keep it closed during setup and removal.
2. On **Tracking**, choose **TrackIR → Set up game…**, then **Euro Truck Simulator 2** or **American Truck Simulator**. If the game folder was approved previously, Headway finds it automatically. Otherwise **Allow game access…** opens the default Steam location for confirmation. Use **Choose another folder…** for another library. For other titles, select **Other Steam game** and paste a Steam store link. Headway reads the app ID locally and opens the default folder for approval. Previously approved games appear in the list. If the game is in another library, choose its folder manually. The two presets use [227300](https://store.steampowered.com/app/227300/) and [270880](https://store.steampowered.com/app/270880/).
3. Review the selected game and choose **Install receiver**. Headway copies its DLL into the selected prefix under `C:/Headway/` and saves the previous TrackIR registration there before changing it. When output starts, Headway checks approved games for receiver updates. Choose **Update receiver** with the game closed if prompted. It replaces only that game’s Headway DLL and keeps the original backup. Repeat for each game. No changes are made to Steam launch options, saved games, controls or FreeTrack settings.
4. Choose **Start tracking**, then launch one game. **Waiting for game** means Headway is sending on localhost port 45871. **Game connected** means a receiver recently acknowledged a pose. **No game response** means acknowledgments stopped after a connection. Return to the game to resume polling. Check the in-game camera separately. **Invert yaw** and **Invert pitch** default to on for ETS2. Explicit choices in saved profiles are preserved. Both affect game output and the cockpit preview and save with custom profiles. A game's Tobii hardware page may still show no device because this output uses TrackIR.
5. To undo, exit the game, select the same folder and choose **Restore previous receiver** before uninstalling Headway. A different active registration blocks removal to protect later changes.

Compatibility is experimental. The isolated test client accepts Headway's identification. A game can still reject the receiver or require an encrypted profile. The presets validate the folder and check for a clean shutdown in the simulator log. For other games, verify the game is closed yourself.

- **Pause** centers output and suspends sending. Camera capture continues. The live camera uses the median of three frames to reject isolated jumps. For small vertical movements it averages the middle five of seven pitch readings, returning to the recent median during a deliberate nod. Small fluctuations are damped independently on each axis, with faster response during turns. Brief misses hold the last turn for 140 ms, then the view eases toward neutral. At 550 ms without a face, sending suspends until tracking resumes. After a gap longer than 140 ms, three fresh frames restart the median filter and the view blends back over 320 ms. External UDP expires after 250 ms. Stopping tracking or closing the window stops output.

Use **Save as…** to create a named profile from the sliders. Custom profiles save automatically. The three presets reset at launch. The last selected profile is restored from `$XDG_CONFIG_HOME/head-tracking-concept/profiles.ini` (normally under `~/.config`).

## Debug log

Open **Settings → Diagnostics → Copy debug log** after reproducing a mode change or disconnect. The local log records saved mode at startup, radio selection changes, window focus, output start and stop reasons, game acknowledgement changes and Native Tobii discovery events. It excludes camera frames and pose samples.

Every 300 infrared observations, `pipeline_us` reports average times in microseconds. USB wait includes the camera frame interval. Queue time measures how long the image waited for inference. Enhancement and mesh analysis, worker wakeup, filtering and output are timed separately. The total and peak cover receipt of a frame through the end of the worker update. They exclude sensor exposure, filter settling and the game's own processing. Output time includes connection checks, even when no packet is sent. `skipped_session` counts waiting frames and observations replaced with newer ones since tracker startup.

Headway writes `headway/debug.log` under `$XDG_DATA_HOME`, keeps one rotated copy and copies both files in chronological order. In the Flatpak, the host file is under `~/.var/app/io.github.simondelacourt.Headway/data/headway/`.

## Product direction

- First launch should let anyone connect, calibrate and test movement without Steam or a game.
- Keep one default movement profile and optional alternatives. Let users assign one to any game later. An unknown title should use the default. Keep physical calibration separate from per-game sensitivity.
- Put game detection and output choices under optional compatibility settings. Distinguish device connected, output available and game verified. A game accepting two axes does not establish support for all six.
- Check scale, keyboard use, pause and recenter while a game has focus. Compare flight cockpit instruments and wing checks with truck dashboard and mirror checks.

The GTK4 concept uses the shared Rust motion library for sensitivity, dead zone and camera angles. Its separate Cargo project keeps GTK out of command-line tests.

## Display checks

Run `cargo test --locked` in this directory for storage tests. To exercise real GTK widgets on a test desktop with a fresh configuration, use the following command. The calibration window briefly occupies the screen.

```sh
XDG_CONFIG_HOME="$(mktemp -d)" cargo test --locked -- --ignored layout_and_profiles --nocapture
```

Set `HEAD_MOTION_INPUT_PORT=49861` for the display test to exercise live input with synthetic packets, including profile response, pause, recenter, dropout and stop. Keep ports 49861 and 45871 free. Set `CHECK_RESIZE=1` on a desktop with room for an 866 × 704 logical window to exercise five additional widths from 360 to 860. Check scroll reachability after switching between rows and columns. The display test checks a long custom profile name for clipping and truncation, adjusts sensitivity, checks the saved file, switches profiles and advances through all five targets. It checks fullscreen dimensions on Wayland.

Tested on isolated GNOME Wayland virtual monitors with software rendering. Each percentage below is a separate configuration.

| Resolution | Scale |
| --- | --- |
| 800 × 600, 1024 × 768, 1280 × 720, 1366 × 768 | 100% |
| 1920 × 1080 | 100%, 125%, 150%, 200% |
| 2560 × 1440, 3440 × 1440, 5120 × 2160, 1080 × 1920 | 125% |
| 3360 × 1890 | 175% |
| 3840 × 2160 | 150%, 200%, 300% |
| 5120 × 2880 | 200% |

Also check moving a live window between different monitor scales and system font sizes on real desktops before release. Virtual displays do not establish coverage for all compositors or hardware.
