# Verification plan

## Record each run

Record date, build revision, input source, output interface, desktop, display scale, Steam installation type, Proton version, game version and whether OpenTrack is running. For each check record expected and observed behavior, pass/fail/blocked and a short reproduction. Mark untested cases explicitly.

Initial reference environment: Bazzite GNOME, native Steam, ETS2 app ID 227300, Proton 10 and a 5120 × 2160 display at 125%. The prototype uses an existing udev rule and OpenTrack inside the prefix. Repeat packaging tests on a clean environment to avoid relying on either.

## Cab direction and direct delivery

Park the truck in daylight with both mirrors visible. Keep the same seat, camera and game settings across runs. Back up existing integration settings before testing. First observe the prototype, then fully close OpenTrack before testing direct output.

| Input | Expected view |
| --- | --- |
| Neutral for 5 seconds | Centered on the road |
| Yaw left, center, right | Left mirror, road, right mirror |
| Pitch down, center, up | Dashboard, road, upper windshield |
| Return to neutral | No residual tilt, sideways motion or zoom |
| Move only the eyes | Camera stays still |

For direct output, inject 0°, ±20° yaw and ±10° pitch separately, holding each for two seconds with neutral between steps. Compare the command, helper receipt and cab. Log which sign moves which way. Do not infer this from the front-facing octopus. Verify a second launch without any standalone OpenTrack process.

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

## Clean installation

Test with no existing tracker rule, no development checkout and no preinstalled OpenTrack. Record every permission request and manual action. Deny a request, retry it, and verify an actionable error. Check that removing the game integration restores the prior state without affecting saves, other games or unrelated Steam launch options.
