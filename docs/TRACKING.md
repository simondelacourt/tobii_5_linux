# Native Rust infrared tracking

The Linux UVC driver rejected the custom format on the test host. The Rust reader uses vendor interface 0 and TTP image stream 0x050e. Startup also subscribes to 0x0500. Gaze data does not contribute to movement. See [source credits](../ATTRIBUTION.md).

On one Eye Tracker 5 we measured 280 × 280 grayscale, stride 280, about 33 frames/s over four seconds. YuNet exceeded the 0.65 threshold on 90/90 frames with a face and 0/90 in the empty scene, both with and without contrast enhancement. YuNet alone took about 4 ms per image. These short tests measure detection only. Field of view during turns, CPU load, concurrent tracking, latency and accuracy in games remain open.

With camera consent, close other tracker apps and run `cargo run -p head-camera --release --example ir_check` for cadence or `cargo run -p head-camera --release --example detect` for aggregate detection scores. Neither example writes images.

The [reference worker](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/runtime/mediapipe-face-worker.py) uses Python and MediaPipe. The Rust tracker uses YuNet to locate a square crop in the enhanced IR image. A second ONNX session estimates 468 MediaPipe landmarks. A least-squares fit to symmetric reference points gives horizontal and vertical axes. Their cross product gives the direction used to estimate yaw and pitch in radians. A failed detection or low presence score counts as a missed frame. Depth is inferred from one image. [Calibration](../concept/README.md) subtracts the center and solves for motion along the observed right and up directions. Reject small ranges, axes less than 60° apart, swapped targets and inconsistent turns. Output angles represent game movement. Two alignment marks alone cannot recover 3D geometry.

## Comparing EyeChip and IR

The optional IR preview compares tracker-space eyeball centers (0x17, 0x18) with eyelid centers from the face mesh. Eye validity comes from the individual origin flags (0x16, 0x15) or the legacy per-eye status if absent. Headway takes the most recent preceding 0x500 notification received within 50 ms for each image, discarding it after one use. Host arrival order is approximate and does not guarantee simultaneous exposures.

The projection uses negative X/Z and Y/Z for the camera-facing view. A median over 12 paired frames estimates a common pixel scale and offsets, then freezes them. The 10-second comparison counts displayed frames with both eyes from each source. The gap averages the two Euclidean image distances on frames where both sources provided a pair. It measures agreement after alignment, not absolute accuracy or independent depth. Rotation remains image-based. Optional lean uses relative EyeChip translation when reliable at centering. No gaze cursor or recording is involved.

A reset display area can leave all eye positions invalid while the IR stream continues. On one ET5, the display spanned 4 × 4 mm. In a separate opt-in diagnostic, the [tobii-linux reference area](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/tools/app/tobii-ttp-mux.c) restored valid positions. This synthetic area does not describe the physical monitor. Headway never writes it. A USB reset may require setup again.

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

## Processing checks

The USB reader and face model each keep one pending result. When a new result arrives it replaces any waiting result. The output worker wakes on each observation and also runs a 16 ms heartbeat for smoothing, input expiry and UDP. GTK reads the latest preview independently.

Run `cargo test --manifest-path concept/Cargo.toml compare_ir_response -- --nocapture` for the synthetic RC5 comparison. At 70% smoothing and 16 ms intervals, a 10° step reached 5° at 80 ms versus 144 ms in RC5. With a ±0.1° disturbance switching every 96 ms, RMS error increased from 0.015° to 0.037°. This isolates the final response and turn limiter. Measure camera jitter and game latency separately.

For an opt-in stationary test, stop other tracker clients, point `ORT_DYLIB_PATH` at the ONNX Runtime shared library and run the following while facing forward. Use empty temporary XDG config and data directories to isolate the test from personal calibration and logs.

```sh
XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) \
  cargo test --release --locked --manifest-path concept/Cargo.toml profile_live_pipeline -- --ignored --nocapture
```

This opens the camera for 12 seconds and uses a private loopback receiver. The final ten seconds measure output variation around the mean with zero dead zone, zero response curve, 41% horizontal and 35% vertical sensitivity and 70% smoothing. Packet count includes heartbeat updates. No frames or pose histories are written to disk.

### Interpreting the stationary comparison

The test also runs two control models on the same enhanced images. One freezes the first successful crop. The other reproduces the earlier 30% crop update. Compare the paired baseline and adaptive rows for the change in raw angles, separately from output filtering. Compare the paired rows only, since a fixed crop can lose the face. The difference row measures how much the disagreement varies after removing any constant offset. Changes in that row cannot be explained by movement between exposures.

Each axis reports standard deviation over the full interval, variation between one-second means weighted by sample count, pooled variation within seconds, and RMS change between adjacent valid observations. Missing values break the change calculation. These are descriptive statistics. Deliberate motion, drift and estimation errors can all contribute. The output row samples the latest command once per observed image. The smoothing comparison includes worker heartbeat updates too.

EyeChip positions use the latest preceding message within 50 ms of host receipt. Two valid eyes are required. The midpoint measures translation and cannot establish pitch independently. IR eyelid centers are measured in image pixels. Raw angles are mesh estimates in degrees, stabilized values are percentages of normalized travel, and output angles are commands sent to a local receiver. A larger output angle does not establish a larger physical movement.

### Frame processing latency

Headway runs fresh landmark inference on every primary frame. During a stable fit it can reuse the crop for up to three subsequent frames, for at most 120 ms. Loss of confidence or significant displacement triggers detection again on the same frame. The support camera still uses full detection.

With **Face mesh + WHENet**, the pitch worker starts before the mesh fit. Both estimates must describe the same frame and accepted crop. A changed crop discards the preliminary pitch result. The integrated GPU runs the mesh while the CPU handles WHENet. Selecting a discrete GPU runs both models on it. If WHENet fails on the GPU, Headway retries on the CPU. If that fails too, tracking continues with mesh alone.

Every 300 frames, `pipeline_us` records the mean, p50, p95, p99 and peak time from host frame receipt through the output tick in microseconds. A tick can complete even if no packet is sent. A low processing time alone does not measure motion-to-display latency.

For a camera-free comparison use the [scikit-image astronaut fixture](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut). With the local hybrid model and runtime paths configured as described below, select the hybrid strategy and run from the project root.

```sh
export HEADWAY_TEST_PORTRAIT=/path/to/astronaut.png
cargo test --release --locked --manifest-path concept/Cargo.toml compare_frame_latency -- --ignored --nocapture
```

The test moves a grayscale crop of the 512 × 512 portrait at 30.2 ms intervals. It compares serial inference with detection every frame against parallel inference with adaptive detection. Both share the new preprocessing. Each uses 20 warm-up frames and 160 measured frames. Timing includes enhancement, model inference, filters and delivery to a private local UDP socket, excluding capture and display. Raw pose differences show disagreement between implementations. The portrait supplies no ground truth for accuracy.

For a separate **12-second physical Tobii test**, close the tracker first and copy only processing.ini into an isolated configuration directory. The private receiver uses the Native Tobii output format with fixed movement settings. It never launches a game. The lights turn on during capture.

```sh
tmp=$(mktemp -d)
mkdir -p "$tmp/config/head-tracking-concept"
cp "$HOME/.var/app/io.github.simondelacourt.Headway/config/head-tracking-concept/processing.ini" "$tmp/config/head-tracking-concept/"
XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" cargo test --release --locked --manifest-path concept/Cargo.toml live_frame_latency -- --ignored --nocapture
grep pipeline_us "$tmp/data/headway/debug.log"
```

### Quick glance replay

From the repository root, run the following to read the active Flatpak profile and mode without opening the tracker or launching a game.

```sh
XDG_CONFIG_HOME="$HOME/.var/app/io.github.simondelacourt.Headway/config" \
  cargo test --locked --manifest-path concept/Cargo.toml glance_profile -- --ignored --nocapture
```

The test simulates a 15° turn over 120 ms, a 150 ms hold and a 120 ms return. It uses automatic centering and sweeps 30 different offsets between the movement and a 30 ms camera clock. For each threshold the three figures are minimum, median and maximum. The reference is the mapped command for the final head angle. Return time starts when the head starts turning back and ends at 10% remaining. Overshoot is in parts per thousand of the mapped target. The second run sets output smoothing to zero in memory. Camera exposure, inference, transport, game processing and display time are excluded.

Two agreeing yaw increments can shorten the final yaw smoothing time constant by up to half during a quick glance. Pitch retains its normal smoothing. The predictor uses the last two agreeing yaw increments. Its lead is capped at 16 ms of the slower increment's speed and 8% of normalized travel. Prediction stays outside filter history. Single spikes, direction changes, stale input and pose recovery use the normal response.

### Compare pose networks on a single IR recording

The ignored `compare_networks` test is local and interactive. Stop the tracker in Headway, set `ORT_DYLIB_PATH` as above and point `HEADWAY_POSE_MODELS` to a directory with the following evaluation files. See [credits](../ATTRIBUTION.md) for the corresponding model sources. Keep them outside the project.

| Local file | Source file | SHA-256 |
| --- | --- | --- |
| hope.onnx | [head_pose_estimation_hopenet_biwi_mbv2_20211223.onnx](https://github.com/cpppy/HeadPoseEstimation/tree/main/weights) | `7cbcf9dd505142aedf3dd8ce5fe5015f9f2efbf8631235e6d8f88ed400da5beb` |
| when.onnx | [whenet_1x3x224x224_prepost.onnx](https://github.com/PINTO0309/HeadPoseEstimation-WHENet-yolov4-onnx-openvino/releases/tag/v1.0.4) | `28345f49bd38a3e74f5d6b028469fe27b6bf5b09405ffdfa0be4b28db6c2be0e` |
| six.onnx | [6drepnet.onnx](https://huggingface.co/mlboydaisuke/6DRepNet-HeadPose-OpenVINO/tree/main) | `7a0ede49b22803e4e6bacbd3549dbde4e4892217022ef63462a974dd452417ea` |

```sh
cargo test --release --offline --locked --manifest-path concept/Cargo.toml compare_networks -- --ignored --nocapture
```

Set `HEADWAY_MODELS_DRY_RUN=1` for a camera-free smoke test. Otherwise Space starts a 21.6-second IR capture in RAM. Escape cancels capture. The camera closes before replay. No images or pose histories are written to disk.

Each model gets the same enhanced image and accepted Headway face region, resampled to its own input size. Results are conditional on that crop and cannot measure independent face detection. All networks run sequentially on CPU with two intra-op threads. Pose timing includes preprocessing and decoding but excludes shared face detection. Headway also reports a separate combined duration.

Each target lasts 2.4 seconds. Statistics cover the second half of each hold. Center noise pools deviations around each individual center mean. Return span is the range of those five means. Local changes subtract the average of the two neighboring center holds. The prompts do not supply ground-truth angles. A small motion span can make an unresponsive model appear stable.

### Choose a processor and strategy

Stop tracking and open **Settings**. Select CPU or a named Vulkan device under **Processor**. Changes save automatically. Start tracking again. Preferences apply across profiles. An unavailable GPU triggers a visible CPU fallback for the session. Headway retries the saved device at the next tracker start. It uses the Vulkan device UUID so driver enumeration order can change.

- **Face mesh** uses the existing 192 × 192 MediaPipe model. CPU is the default.
- **Dual crop** also evaluates a crop 8% wider on the same frame and averages yaw and pitch. If the second fit fails, the first is used alone.
- **Face mesh + WHENet** experiments with blending pitch from two networks. Mesh still supplies yaw, roll, position and eye landmarks. Both experimental strategies cap the correction at 0.175 radians per axis. Their effect on live accuracy still needs testing.

Each strategy has its own saved calibration. The default continues to use placement-mesh.ini. Switching processors alone preserves the calibration. YuNet detection and filtering run on the CPU. The Vulkan worker receives only resampled crops through a local socket. It warms up before camera capture.

For source builds on x86-64 Linux, run the following from the repository root with a C++17 compiler and unzip available. Use a fresh directory. Optional local WHENet testing requires setting HEADWAY_WHENET to the absolute path of the verified when.onnx described above before running the build script. Do not redistribute experimental weights.

```sh
export HEADWAY_NCNN_DIR="$(mktemp -d)"
bash packaging/build-inference.sh "$HEADWAY_NCNN_DIR"
# With ORT_DYLIB_PATH set and at least one hardware Vulkan device
cargo test --locked --manifest-path concept/Cargo.toml check_processors -- --ignored --nocapture
cargo run --locked --manifest-path concept/Cargo.toml
```

## Position and roll during turns

The tester found the cockpit noticeably steadier with **Head position and roll** off. Use yaw and pitch alone as the baseline for tuning quick glances. The switch disables all three translation axes and roll together, so this observation cannot isolate which axis mattered most.

### Guided measurement

One 42-second run used a Tobii Eye Tracker 5, Face mesh + WHENet and the Ryzen 9 7950X integrated GPU. The test enabled spatial output in memory and sampled Headway’s commands before game delivery. It sent nothing to a game. All 736 sampled hold frames had valid poses. EyeChip supplied a valid eye pair on 652 of them (88.6%). Headway kept EyeChip as its translation source throughout. No GPU fallback occurred.

The table shows mean changes from the initial forward hold. EyeChip and mesh columns show estimated lateral displacement before filtering. The remaining columns show filtered commands in Headway’s coordinate system.

| Prompt | EyeChip X (mm) | Mesh X (mm) | Output X (mm) | Output Y (mm) | Output Z (mm) | Output roll (°) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Turn left | +37.2 | +22.3 | +30.1 | 0.0 | +4.6 | +0.7 |
| Turn right | −38.2 | −27.7 | −30.1 | 0.0 | +31.6 | −5.3 |
| Nod up | −10.4 | −6.4 | −3.5 | +4.7 | +16.0 | −1.5 |
| Nod down | −7.1 | −6.1 | −0.7 | −3.6 | 0.0 | 0.0 |
| Lean left | +17.1 | +10.1 | +11.0 | 0.0 | +4.2 | +2.7 |
| Lean right | −66.7 | −43.3 | −40.4 | −9.0 | 0.0 | −17.2 |
| Lean forward | −9.3 | −8.0 | −2.6 | +14.6 | −16.8 | 0.0 |

During the initial hold, absolute output peaked at 0.7 mm laterally and 0.14° of roll. Vertical and depth output stayed at zero. Both position estimates changed during turns even though the prompts asked the tester to keep their shoulders still. The right turn produced 30.1 mm of lateral output, compared with 40.4 mm during the deliberate right lean.

Some movement may come from the eyes travelling around the neck during rotation. Incidental leaning, estimation error and filter settling could also contribute. The turns differed in magnitude, and depth output still averaged −32.6 mm during the final return to center. There was no independent reference for physical motion. These results do not justify a fixed left/right correction or a neck-pivot model.

### Repeat the check

With camera consent, stop the tracker in Headway and use the [processor setup](#choose-a-processor-and-strategy) above. Select the same strategy and configuration directory for comparable runs. Run the [guided test](../concept/src/cockpit/position_check.rs) from the repository root.

```sh
cargo test --release --locked --manifest-path concept/Cargo.toml guided_position -- --ignored --nocapture
```

Press Space, follow the prompts and hold each position until the next cue. Turn or nod toward the dot, then keep facing forward for deliberate leans. Esc cancels. The test summarizes the final 2.6 seconds of the initial hold and the last 1.4 seconds of each subsequent prompt. It saves no images or pose histories.
