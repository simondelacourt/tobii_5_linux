# Headway

Run `cargo run --locked --manifest-path concept/Cargo.toml` from the repository root with Rust, pkg-config, glib-compile-resources and GTK4 development libraries installed.

## Use the controls

The camera and game output start off. Choose **Use tracker** to see your live head movements. **Stop tracker** releases the tracker and stops output.

Start with **Default profile** and calibrate before changing the sliders. Park in a game and try one comfortable turn, then hold still.

- If the view goes too far, reduce **Left / right** or **Up / down**. With the infrared tracker, Native Tobii scales horizontal sensitivity to leave room for the game's own multiplier. At 60%, a full calibrated turn sends about 33° yaw in Native Tobii and 69° in TrackIR. The final in-game angle depends on game settings. Pitch uses the same range in both modes.
- If the view reaches the right spot too quickly, increase **Smoothing**. It reduces shake and limits turn speed for the infrared tracker. At 45%, a step from center to the maximum output angle takes at least 360 ms. Zero disables both output filters. Face recovery still eases in.
- If small glances move the view too much, increase **Response curve**. It keeps full calibrated reach. Native Tobii applies half the curve strength to horizontal camera movement so the game can apply its own response.

Use **Save as…** to keep your settings. Existing slider values are preserved. The new Native Tobii yaw response also applies to saved profiles. External UDP input keeps its previous mapping and smoothing.

**Recenter** sets the current live direction as neutral.

## Use the Tobii camera

Live tracking requires libusb, permission to access USB device 2104:0313 and Linux ONNX Runtime with API 24 (tested with 1.26). Set `ORT_DYLIB_PATH` if the loader cannot find `libonnxruntime.so.1`. Close other tracker apps first.

Face forward and select **Use tracker**. Hold still until **Tracking** appears, then select **Start output**. Headway sets neutral once from 12 steady camera frames. Each axis uses its own angle relative to that center, with equal response to left and right turns. The center stays fixed through long glances and tracking interruptions. If the bar is far off center, hold still and use **Recenter**. **Show IR** displays the enhanced image locally. The app keeps frames in memory.

### Optional guided calibration

To restore your previous center and custom ranges, stop output and select **Use saved calibration**. Existing calibration files from RC4 and earlier stay on disk and start disabled. Saving a new calibration enables it. Turning the option off starts fresh automatic centering without deleting measurements or changing your sensitivity profile.

1. Move the app to the display above the bar.
2. Select **Calibrate**. Drag the lines to the two marks on the bar. The midpoint shows horizontal offset as a percentage of the screen width. Select **Continue** to save the alignment immediately. Headway restores these marks even if you cancel the remaining steps.
3. Turn your head comfortably toward each dot. When the dot fills in green and the prompt says **Ready**, press and release Space. For the upper dot, lift your chin only slightly. If the tracker loses sight of your face, lower your chin a little and wait for the dot to fill again. Keep the dot in sight. Short, steady nods count. Near center, equal upward and downward movements have equal sensitivity. For very short calibrations, reaching full pitch may take a larger nod than the one used during calibration. Headway limits how much it amplifies them and compensates for a consistent chin dip on turns. The five measurements set neutral and individual ranges for left, right, up and down. Escape cancels. The marks are visual guides. They cannot establish the camera tilt or distance.
4. Use **Back** to redo the previous point during capture. After the fifth point, review the result. If the measurements disagree, Headway suggests a point to repeat. Choose any point and select **Retake** to replace only that measurement. Select **Save calibration** when ready. If the range check fails, you can instead select **Save center only** to keep your previous ranges or use the defaults on first setup. Escape or **Cancel** keeps your last saved head center and movement ranges.
5. Verify turns in the preview. **Recenter** changes neutral for this session. Repeat calibration after moving the bar or switching displays. One calibration is shared across profiles and displays in `$XDG_CONFIG_HOME/head-tracking-concept/placement-mesh.ini`.

The 3D estimator ignores the old five-point detector’s `placement.ini` file. Rejected measurements do not overwrite saved movement ranges.

For an external source, explicitly set `HEAD_MOTION_INPUT_PORT` to a free localhost UDP port. The optional input accepts six little-endian doubles with yaw and pitch in degrees at positions four and five.

## Game output

Under **Game output**, open the current mode and choose **TrackIR** or **Native Tobii (experimental)**. Headway remembers the selection. The selector is locked while sending or paused. To switch, resume if paused, select **Stop output**, choose the new mode and select **Start output**.

### Head position and roll

Enable **Head position and roll** to try leaning sideways, lifting your head, moving closer to the screen and tilting your head. The option is off by default and shared across profiles. Sit normally for the first few frames. Use **Recenter** if you change position. Check the preview and estimated millimetres before driving. The reference resets each session. External UDP input remains yaw and pitch only.

The infrared camera estimates distance from changes in face size, assuming a 600 mm starting distance. The values are approximate. Small movements around center are suppressed independently for tilt (1.5°), sideways and vertical motion (5 mm), and depth (15 mm).

For Native Tobii, start output before launching the game so it loads the current helper. For TrackIR, update the receiver with the game closed. Older receivers only understand yaw and pitch. In ETS2’s Eye Tracking configuration, enable head position and choose a nonzero roll strength if you want tilt. Use the game’s Reset Head binding if the cab needs centering.

### Native Tobii

Use this mode with a game that integrates Tobii directly. Synthetic cab movement was verified in ETS2 under Proton 11. The physical tracker and ATS still need end-to-end testing.

1. Select **Native Tobii (experimental)** and **Set up Native Tobii…**.
2. Select **Copy Steam launch option**. Paste it under the game’s **Properties → General → Launch Options** in Steam. If you already have options, preserve them and put the generated assignment before `%command%`.
3. Place Headway on the display where the game will run. Select **Use tracker**, then **Start output**, then launch the game.
4. To go back to TrackIR, remove the Native Tobii assignment from the game’s Steam launch options and select **TrackIR** in Headway.

Native Tobii uses TCP 4455 for loopback discovery and UDP 45872 for head poses. The Steam launch option starts Headway’s source-built helper in the game’s Proton session. The connection uses the Tobii DLL bundled with the game. Headway does not edit the game’s registry, settings or controls for this mode. Native Tobii support with Steam installed as a Flatpak still needs testing.

### TrackIR

Development Flatpaks with **Games** include a source-built receiver for 64-bit Proton games that use TrackIR. The published v0.1.0-rc.1 bundle does not include it. For a native source build, [build the receiver](../bridge/README.md) first.

1. Launch the game with Proton once, then exit normally. Keep it closed during setup and removal.
2. Select **Games**, then **Euro Truck Simulator 2** or **American Truck Simulator**. If the game folder was approved previously, Headway finds it automatically. Otherwise **Allow game access…** opens the default Steam location for confirmation. Use **Choose another folder…** for another library. For other titles, select **Other Steam game** and paste a Steam store link. Headway reads the app ID locally and opens the default folder for approval. Previously approved games appear in the list. If the game is in another library, choose its folder manually. The two presets use [227300](https://store.steampowered.com/app/227300/) and [270880](https://store.steampowered.com/app/270880/).
3. Review the selected game and choose **Install receiver**. Headway copies its DLL into the selected prefix under `C:/Headway/` and saves the previous TrackIR registration there before changing it. When output starts, Headway checks approved games for receiver updates. Choose **Update receiver** with the game closed if prompted. It replaces only that game’s Headway DLL and keeps the original backup. Repeat for each game. No changes are made to Steam launch options, saved games, controls or FreeTrack settings.
4. Choose **Use tracker** and **Start output**, then launch one game. **Waiting for game** means Headway is sending on localhost port 45871. **Game connected** means a receiver recently acknowledged a pose. **No game response** means acknowledgments stopped after a connection. Return to the game to resume polling. Check the in-game camera separately. **Invert yaw** and **Invert pitch** default to on for ETS2. Explicit choices in saved profiles are preserved. Both affect only game output and save with custom profiles. A game's Tobii hardware page may still show no device because this output uses TrackIR.
5. To undo, exit the game, select the same folder and choose **Restore previous receiver** before uninstalling Headway. A different active registration blocks removal to protect later changes.

Compatibility is experimental. The isolated test client accepts Headway's identification. A game can still reject the receiver or require an encrypted profile. The presets validate the folder and check for a clean shutdown in the simulator log. For other games, verify the game is closed yourself.

- **Pause** centers output and suspends sending. Camera capture continues. The live camera uses the median of three frames to reject isolated jumps. For small vertical movements it averages the middle five of seven pitch readings, returning to the recent median during a deliberate nod. Small fluctuations are damped independently on each axis, with faster response during turns. Brief misses hold the last turn for 140 ms, then the view eases toward neutral. At 550 ms without a face, sending suspends until tracking resumes. After a gap longer than 140 ms, three fresh frames restart the median filter and the view blends back over 320 ms. External UDP expires after 250 ms. Switching input, calibrating or closing stops output.

Use **Save as…** to create a named profile from the sliders. Custom profiles save automatically. The three presets reset at launch. The last selected profile is restored from `$XDG_CONFIG_HOME/head-tracking-concept/profiles.ini` (normally under `~/.config`).

## Debug log

Select **Copy debug log** under **Game output** after reproducing a mode change or disconnect. The local log records saved mode at startup, radio selection changes, window focus, output start and stop reasons, game acknowledgement changes and Native Tobii discovery events. It excludes camera frames and pose samples.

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
