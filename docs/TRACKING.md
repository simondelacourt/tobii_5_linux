# Native Rust infrared tracking

The Linux UVC driver rejected the custom format on the test host. The Rust reader uses vendor interface 0 and TTP image stream 0x050e. Startup also subscribes to 0x0500. Gaze data does not contribute to movement. See [source credits](../ATTRIBUTION.md).

On one Eye Tracker 5 we measured 280 × 280 grayscale, stride 280, about 33 frames/s over four seconds. YuNet exceeded the 0.65 threshold on 90/90 frames with a face and 0/90 in the empty scene, both with and without contrast enhancement. YuNet alone took about 4 ms per image. These short tests measure detection only. Field of view during turns, CPU load, concurrent tracking, latency and accuracy in games remain open.

With camera consent, close other tracker apps and run `cargo run -p head-camera --release --example ir_check` for cadence or `cargo run -p head-camera --release --example detect` for aggregate detection scores. Neither example writes images.

The [reference worker](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/runtime/mediapipe-face-worker.py) uses Python and MediaPipe. The Rust tracker uses YuNet to locate a square crop in the enhanced IR image. A second ONNX session estimates 468 MediaPipe landmarks. A least-squares fit to symmetric reference points gives horizontal and vertical axes. Their cross product gives the direction used to estimate yaw and pitch in radians. A failed detection or low presence score counts as a missed frame. Depth is inferred from one image. [Calibration](../concept/README.md) subtracts the center and solves for motion along the observed right and up directions. Reject small ranges, axes less than 60° apart, swapped targets and inconsistent turns. Output angles represent game movement. Two alignment marks alone cannot recover 3D geometry.

## Earlier Zig baseline

This is the baseline for [tasks 04 and 05](TASKS.md). Source paths refer to the local ETS2 branch of TobiiArgus, based on [deeb856](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/tree/deeb856d542e4c4d31bbf066462c514a71d89d0c). The local changes are outside this Rust project. Test the prototype before assuming the same behavior in upstream builds.

## From the tracker to the cab

| Step | Evidence in the Zig checkout | What happens |
| --- | --- | --- |
| USB | `driver/src/libusb_transport.zig` lines 20, 54 and 97 | Claims vendor interface 0 and reads bulk endpoint 0x83. The video stream advertises endpoint 0x82. |
| Decode | `driver/src/tobiifree_core.zig` lines 1207–1254 and 1348 | Decodes TTP notification 0x500 into a gaze sample containing left and right eye positions in millimetres. |
| Delivery | `applications/tobiifreed/src/main.zig` function `onGaze` and `driver/src/socket_source.zig` lines 53–57 | The daemon forwards samples through a local socket. The bridge subscribes to gaze data. |
| Head-only mode | `applications/tobiifree-opentrack/src/main.zig` function `onGaze` | Requires both eyes for a fresh estimate, fixes the gaze point at screen center and sets both gaze weights to zero. Retains the 3D eye positions. |
| Angles | `applications/tobiifree-opentrack/src/tobii_filter.zig` lines 1140–1148, 1192–1199 and 1318–1321 | Compares the eye line and midpoint against the seated reference. |
| Game output | `applications/tobiifree-opentrack/src/main.zig` functions `onGaze` and `sendPacket` | Sends yaw and pitch over UDP to OpenTrack. Translation and roll are zero in the local build. |

No facial image is decoded by this path. The tracker itself can use its sensor to produce the eye measurements. The Linux app receives the measurements.

## Why the camera can feel wrong

- **Yaw.** Compute the angle of the line between the eyes in the horizontal plane with `atan2(right.z − left.z, right.x − left.x)`. Subtract the neutral angle. The default preset flips yaw for X4. Verify the sign against ETS2 independently.
- **Pitch.** Compute `atan((eye_midpoint.y − neutral.y) / neck_length)`. At the default 130 mm neck length, raising both eyes 20 mm produces roughly 8.7° of pitch before filtering and amplification, even if the driver keeps facing forward.
- **Calibration.** Center head averages a seated reference over 90 samples. It removes an offset. Looking at nine targets calibrates gaze. Neither procedure can separate vertical translation from head rotation using these two eye positions alone.
- **Output.** The response curve, dead zone, smoothing and sign settings change the relationship between the physical estimate and the game. Compare the estimate, the transmitted pose and the cab independently.

## Infrared research decision

1. Try the device's advertised UVC path on Linux with consent. Record driver binding, negotiated format, real frame cadence and whether the face remains visible through normal turns. Do not equate an advertised endpoint with usable frames.
2. Separately assess in-band TTP images. [njmill/tobii-linux](https://github.com/njmill/tobii-linux) reports an infrared reader and MediaPipe pose estimation. The Rust experiment above uses this transport. No installer or vendor binary is needed to review the claim.
3. For each usable source, test whether nose, eye and chin landmarks stay visible. Compare an upright lean against a nod, a stationary glance against a turn, and a blink against sustained loss. Measure axis leakage in degrees, recovery time, CPU and frame pacing on the same host.
4. Record the result for each path as usable, blocked or unverified. Recommend a default with measured tradeoffs. If only the eye-origin method works, describe the pitch limitation and offer yaw-only mode.

[Tobii's specifications](https://help.tobii.com/hc/en-us/articles/360012483818-Specifications-for-Eye-Tracker-5) and [facial-point explanation](https://help.tobii.com/hc/en-us/articles/360019437578-Technology-behind-head-tracking) establish the high-level approach used by the official product. The exact model, landmarks and USB transport remain unverified.
