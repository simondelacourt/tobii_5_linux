# Headway

Run `cargo run --locked --manifest-path concept/Cargo.toml` from the repository root with Rust, pkg-config, glib-compile-resources and GTK4 development libraries installed.

## Use the controls

The app starts in simulation with output off. Drag the head to try a profile or choose **Test motion** for the 18-second reference sequence. The test uses fixed angles so it bypasses sensitivity. **Recenter** sets the current live direction as neutral or resets the simulated head.

## Use the Tobii camera

Live tracking requires libusb, permission to access USB device 2104:0313 and Linux ONNX Runtime with API 24 (tested with 1.26). Set `ORT_DYLIB_PATH` if the loader cannot find `libonnxruntime.so.1`. Close other tracker apps first.

1. Move the app to the display above the bar. Face forward as you choose **Use tracker**. Hold still while the tracker centers. **Show IR** displays the enhanced image locally. The app keeps frames in memory. **Use preview** releases the tracker.
2. Select **Calibrate**. Drag the lines to the two marks on the bar. The midpoint shows horizontal offset as a percentage of the screen width. Select **Continue**.
3. Turn your head toward each dot, hold still for a second and press Space. The five measurements set neutral, direction and range for yaw and pitch. Escape cancels. The marks are visual guides. They cannot establish the camera tilt or distance.
4. Verify turns in the preview. **Recenter** changes neutral for this session. Repeat calibration after moving the bar or switching displays. One calibration is shared across profiles and displays in `$XDG_CONFIG_HOME/head-tracking-concept/placement-mesh.ini`.

The 3D estimator ignores the old five-point detector’s `placement.ini` file. Repeat **Calibrate** once for the new model. A failed calibration leaves saved settings intact.

**Try calibration** in simulation is a demo. For an external source, explicitly set `HEAD_MOTION_INPUT_PORT` to a free localhost UDP port. The optional input accepts six little-endian doubles with yaw and pitch in degrees at positions four and five.

## Game output

- **Start output** sends the displayed angles to the [Rust receiver](../bridge/README.md) on localhost UDP port 45871. **Sending** confirms local transmission only. This does not install a DLL or modify Steam. The app does not detect whether a game is listening.
- **Pause** centers output and suspends sending. Camera capture continues. The live camera uses the median of three frames to reject isolated jumps. Small fluctuations are damped independently on each axis, with faster response during turns. Brief misses hold the last turn for 140 ms, then the view eases toward neutral. At 550 ms without a face, sending suspends until tracking resumes. External UDP expires after 250 ms. Switching input, calibrating or closing stops output.

Use **Save as…** to create a named profile from the sliders. Custom profiles save automatically. The three presets reset at launch. The last selected profile is restored from `$XDG_CONFIG_HOME/head-tracking-concept/profiles.ini` (normally under `~/.config`).

## Product direction

- First launch should let anyone connect, calibrate and test movement without Steam or a game. With no device, offer a clearly marked simulation.
- Keep one default movement profile and optional alternatives. Let users assign one to any game later. An unknown title should use the default. Keep physical calibration separate from per-game sensitivity.
- Put game detection and output choices under optional compatibility settings. Distinguish device connected, output available and game verified. A game accepting two axes does not establish support for all six.
- Check scale, keyboard use, pause and recenter while a game has focus. Compare flight cockpit instruments and wing checks with truck dashboard and mirror checks.

The GTK4 concept uses the shared Rust motion library for sensitivity, dead zone and camera angles. Its separate Cargo project keeps GTK out of command-line tests.

## Display checks

Run `cargo test --locked` in this directory for storage tests. To exercise real GTK widgets on a test desktop with a fresh configuration, use the following command. The calibration window briefly occupies the screen.

```sh
XDG_CONFIG_HOME="$(mktemp -d)" cargo test --locked -- --ignored --nocapture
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
