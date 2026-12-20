# Verification plan

## Record each run

Record date, build revision, input source, output interface, desktop, display scale, Steam installation type, Proton version, game version and whether OpenTrack is running. For each check record expected and observed behavior, pass/fail/blocked and a short reproduction. Mark untested cases explicitly.

Initial reference environment: Bazzite GNOME, native Steam, ETS2 app ID 227300, Proton 10 and a 5120 × 2160 display at 125%. The prototype uses an existing udev rule and OpenTrack inside the prefix. Repeat packaging tests on a clean environment to avoid relying on either.

## Validation record

At `74a63a7` (RC3) with the local mode confirmation changes, 21 workspace and 17 GTK package tests passed using a fresh Cargo target directory. The ONNX blank-frame test and GTK layout and profile test also passed separately on the installed runtime and a virtual 1920 × 1080 display respectively. The 18-second dry run printed neutral between ±20° yaw and ±10° pitch. Both Windows components cross-built using the [packaging commands](../packaging/build-flatpak.sh). The existing local Flatpak matched its adjacent checksum.

These checks used no physical camera or game. They exclude the document portal and isolated Proton integration tests. The in-game results below come from earlier player observations. Game version and exact build for the TrackIR run were not recorded.

- ETS2 TrackIR resumed after Alt-Tab and pitch was correct. Yaw was reported reversed during testing. Repeat both axes on the candidate build.
- ETS2 Native Tobii recognized the provider and [moved the cab during replay](TOBII-PROBE.md#cab-movement-investigation). The standalone probe verified directions and neutral. Live reports of fast turns and intermittent input loss leave the driving benchmark open. Compare changes to the game multiplier and Headway response one at a time, then check reacquisition separately.

### Movement tuning after RC3

The development build passed 29 automated GTK package tests and a separate 1920 × 1080 GTK calibration and profile run. Synthetic checks cover different comfortable ranges in all four directions, yaw gain by mode, speed limits at 8, 16 and 32 ms intervals, reversal, and a second dropout during recovery. The Flatpak passed its checksum and temporary installation runtime check.

Additional tests check the onset of small turns, vertical jitter, and deliberate nods. Synthetic pitch tests check both signs of a short nod, unequal up and down travel, and center dead zones of 10% and 30%. For live acceptance, keep the game's response settings fixed and start with the default profile. Calibrate at comfortable limits. Hold each mirror turn and dashboard glance for five seconds. Check final reach separately from time to settle. Repeat with higher smoothing and confirm the same final angle. Check an ordinary blink, an extended face loss and a second loss during return. Confirm there is no abrupt jump and that the game follows again. Record game multipliers alongside the results.

### RC5 automatic centering

The development build passed 32 app tests and an isolated GTK run with synthetic input. The GTK run covered widths from 360 to 860 logical pixels and restored a pre-RC5 calibration after toggling between automatic and saved settings. Synthetic tests checked turns in both directions, held glances, loss and reacquisition. Live driving with automatic centering remains open.

## Cross-game compatibility

Verify that setup, neutral preview, calibration and manual profile selection work with no Steam client running. Exercise a default profile without a game identifier. Check that overrides for one title never change another.

Select a flight simulator with a documented head input or camera binding. Record title, version, native or Proton runtime, output protocol and supported axes. Look left and right at the wings, down at the instruments and back to the horizon. Check a sustained turn, center stability and coexistence with a flight stick, throttle and rudder pedals. Record roll and positional tracking separately. Repeat with the packaged build.

Report each combination as verified, failed or untested. All flight simulator support is currently untested.

## Driving benchmark

Use the familiar Windows Tobii driving experience as the reference. Record driver feedback or observations from normal gameplay, without acquiring or analyzing proprietary binaries. Keep the same seating distance, cab view and field of view across comparisons. If a Windows comparison is unavailable, mark similarity unverified.

| Check | ETS2 · 227300 | ATS · 270880 |
| --- | --- | --- |
| Native synthetic input reaches the cab via Proton | Passed · Native Tobii, Proton 11 | Untested |
| Flatpak works without tracker binaries inside Proton | Partial · tracking runs on Linux, Native Tobii uses a Proton helper | Untested |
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

## Automatic centering

Test with no settings and with an RC4 calibration file. Face forward and hold still until tracking starts. Compare equal left and right turns, including with a slight nod. Hold a turn for five seconds, leave the frame and return. Check that the neutral direction has stayed fixed. With output stopped, switch **Use saved calibration** on and off and restart. Check that the preference persists and the original measurements and profile still match.

## Guided calibration

1. Sit in the normal driving position. Face the center target, hold still for a second and release Space after pressing it. Holding Space must never advance multiple points. Check that Back lets you replace the previous point.
2. For range calibration, ask the driver to **turn their head** toward left, right, upper and lower targets in turn. Measure comfortable movement and unintended motion on the other axis. Repeat an unclear direction before saving. Check the upper target with a small nod. Verify loss of face produces guidance to lower the chin and that the target fills on a steady reading. Try short nods and a slight common chin dip during both turns. Verify that green targets allow a full calibration, that the saved ranges reload, and that turns do not introduce large pitch changes. Save after correcting one measurement. Cancel a second run after Continue and verify that the bar alignment persists independently of the center and ranges. On a failed range check, verify that Save center only updates the center while preserving the previous movement ranges.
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

Select Native Tobii and pause Headway before starting output. Switch away and back. Verify the mode stays locked and the status reads **Paused · Native Tobii**. Resume, start output and repeat. Check that the selected mode and discovery listener survive pause and resume. Stop output and explicitly select TrackIR from the menu. Only the deliberate switch should log a mode change.

While parked, check both axes in the cab. Switch to Headway for at least
five seconds, then return to the cab. Repeat twice, including once with the
game paused. The game may stop polling while inactive. Confirm that movement
returns without restarting output, the view centers when input stops and
the game log has no new TrackIR data errors. Check pitch with the same
profile before and after the focus change. The in-game Tobii hardware page
does not measure TrackIR connectivity.

### Experimental head position and roll

Synthetic coverage includes crop changes, turns, tilt, lean, depth, outlier filtering and recentering. Both receivers accepted synthetic six-axis packets under Proton 11. The GTK test checks that external UDP input stays compatible with yaw and pitch when the option is on.

Live validation is pending. With the new receiver and a parked cab, enable the extra axes in Headway and in the game. Recenter, hold still for ten seconds, then lean right, sit taller, lean closer and tilt separately. Check each direction in the preview and cab. Turn in place and check for unintended vertical motion. Repeat after losing tracking, pausing and switching focus. Disable the option and confirm that only yaw and pitch remain.
