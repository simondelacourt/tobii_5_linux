# Head tracking concept

Run `cargo run --locked --manifest-path concept/Cargo.toml` from the repository root with Rust, pkg-config and GTK4 development libraries installed.

The preview is simulated. It does not open a camera, claim a tracker, send game input or modify Steam. Drag the head, switch between Default, Gentle and Responsive, then adjust horizontal or vertical response. Use **Save as…** to create a named profile from the current sliders. Edits to custom profiles save automatically. The three presets reset at launch. The last selected profile is restored from `$XDG_CONFIG_HOME/head-tracking-concept/profiles.ini` (normally under `~/.config`). Pause freezes dragging and Recenter restores neutral. Try calibration presents five targets. Space advances and Escape cancels. Calibration is simulated and stores no measurements.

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

Set `CHECK_RESIZE=1` on a desktop with room for an 866 × 666 logical window to exercise five additional widths from 360 to 860. Check scroll reachability after switching between rows and columns. The display test checks a long custom profile name for clipping and truncation, adjusts sensitivity, checks the saved file, switches profiles and advances through all five targets. It checks fullscreen dimensions on Wayland.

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
