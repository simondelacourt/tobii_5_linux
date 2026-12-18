# Verification plan

## Record each run

Record date, build revision, input source, output interface, desktop, display scale, Steam installation type, Proton version, game version and whether OpenTrack is running. For each check record expected and observed behavior, pass/fail/blocked and a short reproduction. Mark untested cases explicitly.

Initial reference environment: Bazzite GNOME, native Steam, ETS2 app ID 227300, Proton 10 and a 5120 × 2160 display at 125%. The prototype uses an existing udev rule and OpenTrack inside the prefix. Repeat packaging tests on a clean environment to avoid relying on either.

## Cross-game compatibility

Verify that setup, neutral preview, calibration and manual profile selection work with no Steam client running. Exercise a default profile without a game identifier. Check that overrides for one title never change another.

Select a flight simulator with a documented head input or camera binding. Record title, version, native or Proton runtime, output protocol and supported axes. Look left and right at the wings, down at the instruments and back to the horizon. Check a sustained turn, center stability and coexistence with a flight stick, throttle and rudder pedals. Record roll and positional tracking separately. Repeat with the packaged build.

Report each combination as verified, failed or untested. All flight simulator support is currently untested.

## Driving benchmark

Use the familiar Windows Tobii driving experience as the reference. Record driver feedback or observations from normal gameplay, without acquiring or analyzing proprietary binaries. Keep the same seating distance, cab view and field of view across comparisons. If a Windows comparison is unavailable, mark similarity unverified.

| Check | ETS2 · 227300 | ATS · 270880 |
| --- | --- | --- |
| Native synthetic input reaches the cab via Proton | Untested | Untested |
| Flatpak works without tracker binaries inside Proton | Untested | Untested |
| Normal Steam launch restores the right profile | Untested | Untested |
| Both mirrors reachable comfortably, no abrupt acceleration or drifting at rest | Untested | Untested |
| Dashboard glance and return to road feel natural | Untested | Untested |
| Wheel pause and recenter work while steering and pedals remain usable | Untested | Untested |
| Game restart, USB reconnect and clean removal | Untested | Untested |

Hold a fixed turn for five seconds. The camera must settle and stay there without continuing to pan. Compare small and large turns, time to settle, overshoot, center drift and left/right symmetry. Record which settings need adjustment to match the reference. Test switching games with distinct sensitivities and confirm settings remain independent.

## Cab direction and direct delivery

Park the truck in daylight with both mirrors visible. Keep the same seat, camera and game settings across runs. Back up existing integration settings before testing. First observe the prototype, then fully close OpenTrack before testing direct output.

| Input | Expected view |
| --- | --- |
| Neutral for 5 seconds | Centered on the road |
| Yaw left, center, right | Left mirror, road, right mirror |
| Pitch down, center, up | Dashboard, road, upper windshield |
| Return to neutral | No residual tilt, sideways motion or zoom |
| Move only the eyes | Camera stays still |

Run `cargo run --locked --example replay` from the repository root for a dry run. The example prints each command and its hold time. The [Linux joystick experiment](../joystick/README.md) sends the same sequence to two absolute axes, bypassing profile sensitivity.

For direct output, inject 0°, ±20° yaw and ±10° pitch separately, holding each for two seconds with neutral between steps. Compare commanded angles, native device events and cab movement. Log which sign moves which way. Do not infer this from the front-facing octopus. Verify a second launch without OpenTrack or any separate Windows tracker process. For the [receiver experiment](../bridge/README.md), verify the loaded DLL path and confirm rollback restores the previous client. Test native-only outputs separately. Repeat with Steam Input enabled and disabled.

## Synthetic regression cases

Use generated samples and a controllable clock. The historical replay used 30 ms per frame. Repeat at a different cadence to expose frame-count assumptions.

| Sequence | Expected behavior |
| --- | --- |
| Neutral, single 22° spike, neutral | No visible turn |
| Sustained 22° yaw, three missing frames, same pose | Turn accepted and held through a brief blink |
| Hold the turn, lose one eye for 70 frames, face forward | Ease to center. Remain there on reacquisition |
| Reappear at −16° yaw with 28 mm vertical displacement, then neutral | Accept new yaw and pitch. Return to zero without sticking |
| Stop sample callbacks during a turn | Timeout clears stale output even without another callback |
| Disconnect USB, then reconnect | Show device state and resume once without duplicate readers |

For the first comparison, use the prototype's 250 ms hold and 120°/s return speed. For a held 106° output, allow 1.2 seconds to reach neutral under continuous loss. These are starting values to tune against driving tests. Output signs and magnitudes depend on the response curve.

## Guided calibration

1. Sit in the normal driving position. Face the center target, press Space and hold still while the progress ring fills. Reject incomplete readings. A cancelled attempt keeps the previous center.
2. For range calibration, ask the driver to **turn their head** toward left, right, upper and lower targets in turn. Measure comfortable movement and unintended motion on the other axis. Repeat an unclear direction before saving. This is planned work.
3. Preview mirror checks and dashboard movement. Let the driver confirm or retry. Verify that restarting retains sensitivity and inversion and allows recentering after a seat change.
4. Keep optional nine-point **gaze** calibration separate. Looking at dots with only the eyes cannot establish comfortable head rotation or in-game direction.
5. Check every control on a 5K display and a standard 1080p display. Verify keyboard navigation, cancellation, readable labels, and no clipped controls.

## Rust build checks

1. Start from a clean checkout with no Zig compiler, Zig cache, TobiiArgus checkout or prebuilt prototype components. Build the tracker for Linux and cross-build the optional Proton receiver separately from Rust source. Run the Rust tests, including synthetic pose replay.
2. Review Cargo dependencies, build scripts, Flatpak sources and bundled binaries for Zig tools or artifacts. Record the source and licence of each required native library. A missing compiler alone cannot rule out prebuilt Zig code.
3. Build the Flatpak from that checkout. On a clean host, confirm live tracking works with no prototype daemon, socket or settings. Repeat the cab direction and recovery tests.

## Clean installation

Test with no existing tracker rule, no development checkout and no preinstalled OpenTrack. Record every permission request and manual action. Deny a request, retry it, and verify an actionable error. Check that removing the game integration restores the prior state without affecting saves, other games or unrelated Steam launch options.

### Focus recovery

While parked, check both axes in the cab. Switch to Headway for at least
five seconds, then return to the cab. Repeat twice, including once with the
game paused. The game may stop polling while inactive. Confirm that movement
returns without restarting output, the view centers when input stops and
the game log has no new TrackIR data errors. Check pitch with the same
profile before and after the focus change. The in-game Tobii hardware page
does not measure TrackIR connectivity.
