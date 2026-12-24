# Credits and source provenance

The Linux joystick probe uses [evdev 0.13.2](https://crates.io/crates/evdev/0.13.2) under MIT or Apache-2.0 for Rust access to Linux uinput. It needs no separate native library. See Cargo.lock for transitive dependencies. The experimental Zig build lives in a separate checkout. The following credits describe the work behind our research.

## Tracking stability

Thanks to **njmill and the tobii-linux contributors** for documenting their [tracking consistency investigation](https://github.com/njmill/tobii-linux/blob/main/docs/integrations/tracking-consistency.md) and [head-position experiments](https://github.com/njmill/tobii-linux/blob/main/docs/integrations/head-position-estimator.md) ([Apache-2.0](https://github.com/njmill/tobii-linux/blob/main/LICENSE)). Their findings about repeated measurements, elapsed-time filtering and apparent depth changes during nods informed Headway’s Rust implementation. Headway’s adaptive crop and same-image comparisons were developed from our own IR measurements. No upstream capture files, personal calibration or Python runtime are included.

## Native infrared input

- For the diagnostic eye overlay, Headway implements the eye position fields described in [Aetherall and the tobiifree contributors’ XDS layout](https://github.com/Aetherall/tobiifree/blob/main/driver/src/tobiifree_core.zig#L1050-L1100) and the [TobiiArgus decoder](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/blob/deeb856d542e4c4d31bbf066462c514a71d89d0c/driver/src/tobiifree_core.zig#L1207-L1324). Both are credited below under GPLv3. Headway reads the display area for diagnostics. The app does not set it.

- On 2026-12-18 we adapted the USB session, subscriptions and image decoder from [njmill and the tobii-linux contributors](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/tools/app/tobii-ttp-mux.c) to Rust in `camera/src/usb.rs`. This version reads images in memory and omits recording and display configuration. [Apache-2.0 licence](camera/LICENSE-ttp).
- [YuNet 2023mar](https://github.com/opencv/opencv_zoo/tree/48b10fa505aeb51fbd127fc60a5c660040e823b7/models/face_detection_yunet), copyright 2020 Shiqi Yu, [MIT notice](camera/models/LICENSE). Included unchanged as `camera/models/yunet.onnx` from `face_detection_yunet_2023mar.onnx` on 2026-12-18. SHA-256 `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4`.
- Google and the MediaPipe contributors, [face landmark model](https://storage.googleapis.com/mediapipe-assets/face_landmark.tflite) and [canonical reference geometry at v0.10.21](https://github.com/google-ai-edge/mediapipe/blob/v0.10.21/mediapipe/modules/face_geometry/data/canonical_face_model.obj). [Apache-2.0](camera/models/LICENSE-mediapipe) and [upstream model licensing discussion](https://github.com/google-ai-edge/mediapipe-samples/issues/407). On 2026-12-18 we converted the model to ONNX with expanded float weights and channel-first layout. The selected symmetric vertices in `camera/src/mesh.rs` have their Y and Z signs reversed to match the image coordinates.
- [rusb](https://github.com/a1ien/rusb) (MIT) interfaces with [libusb](https://github.com/libusb/libusb) (LGPL-2.1-or-later). [ort](https://github.com/pykeio/ort) (MIT or Apache-2.0) dynamically loads [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT). See the Cargo lockfiles for Rust dependencies. The optional loopback input accepts the six-double format without launching external helpers.

The GitHub test bundle includes [ONNX Runtime 1.24.4 for Linux x86_64](https://github.com/microsoft/onnxruntime/releases/tag/v1.24.4) from the upstream CPU archive. The packaging script verifies its SHA-256 and copies the MIT licence and third-party notices to the application licence directory.

### Reproducing the converted landmark model

Run [convert_model.py](camera/models/convert_model.py) in a temporary directory with the downloaded TFLite path as its argument. Only the offline conversion uses Python. Tested with Python 3.12, tflite 2.18.0, numpy 2.5.5, onnx 1.24.0, onnxruntime 1.32.0 and ai-edge-litert 2.5.0. The converter compares both outputs on three deterministic inputs.

| File | SHA-256 |
| --- | --- |
| face_landmark.tflite | `1055cb9d4a9ca8b8c688902a3a5194311138ba256bcc94e336d8373a5f30c814` |
| camera/models/face_landmark.onnx | `7497ec2071b6d2351681b214111648570e6fab9c80f769f76afe5ca0b0f42115` |
| canonical_face_model.obj | `8bac80443397e113f41a8b565ea72c59390bc031d9defab289dba7bc0c54e618` |

## Foundations

- **[Aetherall and the tobiifree contributors](https://github.com/Aetherall/tobiifree)** developed the USB protocol implementation, driver and Linux daemon on which the prototype depends. [GPL version 3](https://github.com/Aetherall/tobiifree/blob/main/LICENSE).
- **[Ridoc and the TobiiArgus contributors](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/tree/deeb856d542e4c4d31bbf066462c514a71d89d0c)** built the OpenTrack bridge, head movement estimation and calibration interface we evaluated. Our local prototype adapts that revision for head-only steering, tracking recovery and guided centering. [GPL version 3](https://github.com/Ridoc/Tobii5-for-OpenTrack-Linux/blob/deeb856d542e4c4d31bbf066462c514a71d89d0c/LICENSE).

## Rust receiver experiment

The NPClient frame layout, angle scaling, exported function declarations and fixed-size checksum in `bridge/src/frame.rs` and `bridge/src/lib.rs` were implemented on 2026-12-18 with reference to [uglyDwarf’s LinuxTrack client](https://github.com/uglyDwarf/linuxtrack/blob/205f8d65107059061645f9c1a3c7a2c5828383d5/src/wine_bridge/client/NPClient_main.c) and the [OpenTrack adaptation](https://github.com/opentrack/opentrack/blob/04a6ea003dc4613c8416e8fe261c73f3911c617e/contrib/npclient/npclient.c). The Rust checksum handles only the 68-byte pose frame. The transport is a new loopback protocol. The two fixed NP_GetSignature text fields in bridge/src/lib.rs reproduce the output of the linked OpenTrack source (lines 380–464), including its EyeControl Technologies notices. They are protocol constants. No vendor binary or game key was used. Review redistribution of these fields before publishing.

LinuxTrack credits uglyDwarf, copyright 2015. See the [MIT notice](bridge/LinuxTrack-LICENSE.md) and [OpenTrack module credits](bridge/README-CREDIT.txt). LinuxTrack’s client header identifies historical use of winedump. Our experiment used published source and did not download or analyze Windows binaries. Review provenance and distribution terms before shipping a game adapter.

## Other references

- [OpenTrack contributors](https://github.com/opentrack/opentrack) provided the separate application used to test the prototype’s UDP output. Review [module licences](https://github.com/opentrack/opentrack/blob/master/OPENTRACK-LICENSING.txt), file headers and third-party notices individually before reuse.
- [njmill and the tobii-linux contributors](https://github.com/njmill/tobii-linux) documented a possible route to infrared frames and facial tracking. [Apache License 2.0](https://github.com/njmill/tobii-linux/blob/main/LICENSE). External models have their own terms.
- [Lawstorant and the Boxflat contributors](https://github.com/Lawstorant/boxflat) inspired the device-oriented desktop experience. [GPL version 3](https://github.com/Lawstorant/boxflat/blob/main/LICENSE).
- Tobii’s [head tracking documentation](https://help.tobii.com/hc/en-us/articles/360019437578-Technology-behind-head-tracking) and SCS Software’s [input documentation](https://modding.scssoft.com/wiki/Documentation/Engine/Advanced_input_configuration) inform our compatibility goals. This is an independent community project.

## When importing or porting material

For each reused component, record the upstream URL, exact revision, source and destination paths, original copyright and permission notices, applicable licence, dated changes and location of the bundled licence text. Include attribution required by any upstream NOTICE file. Record dependencies, models and assets separately. Verify terms at the revision used before merging.

Treat a direct Rust translation as derived work. Keep the upstream notices in the relevant files and mark modifications. General acknowledgements here cannot replace required notices. If the Zig prototype is distributed separately, provide its actual modified source and corresponding build instructions with that distribution.

Before a release, verify credits in the application and packaged licences, and make the complete corresponding source and build scripts for the shipped version available alongside the download.

## Optional discovery experiment

The request header layout in `examples/tobii_discovery.rs` was informed by
[njmill and contributors' middleware source](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/app/tobii-middleware-spy.py)
([Apache-2.0](camera/LICENSE-ttp)). The Rust check uses synthetic tests and
includes no captured reply data. See [the experiment](docs/TOBII.md).

## Experimental Tobii provider

Rust ports by Headway, adapted on 2026-12-18 from njmill and the tobii-linux
contributors at revision `4f3c94f09dc82d900e105f39e1fde34ad0fc3c17`.
The [Apache 2.0 licence](camera/LICENSE-ttp) in this tree matches the upstream
licence byte for byte.

- [TCP middleware](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/app/tobii-middleware-spy.py) informed `src/tobii.rs`. We generate metadata, dimensions, and availability events from typed fields. No raw captures, gaze stream, packet logs or hardware serials are bundled.
- [Wine provider](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/tools/app/tobii-middleware-pipe-spy.c) informed `bridge/src/sesp.rs` and `bridge/src/bin/headway-provider.rs`. We use bounded buffers, correct overlapping table and display fields, replace upstream identifiers with a synthetic ID, omit pipe scanning and use Headway’s loopback poses with neutral timeout.
- [Wine bridge lifecycle](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/runtime/wine_bridges.py) informed the use of the matching Wine runner and prefix. The experimental helper serves one prefix. No automatic process scanning is included.

Upstream documents prior binary analysis. Headway used published source and
original synthetic tests. We did not download or inspect proprietary binaries.

## Optional research comparisons

The ignored Rust test in `concept/src/cockpit/model_check.rs` evaluates separately supplied ONNX models. No comparison weights ship with Headway. We used the following sources for model input conventions and output interpretation.

- [cpppy’s MobileNetV2 Hopenet variant](https://github.com/cpppy/HeadPoseEstimation/blob/main/deploy/head_pose_est_api.py), based on [Ruiz et al., Hopenet](https://github.com/natanielruiz/deep-head-pose). The 112-pixel model uses 60 bins per axis.
- [Zhou and Gregson, WHENet](https://github.com/Ascend-Research/HeadPoseEstimation-WHENet), [PINTO0309’s v1.0.4 ONNX export](https://github.com/PINTO0309/HeadPoseEstimation-WHENet-yolov4-onnx-openvino/releases/tag/v1.0.4) and [inference example](https://github.com/PINTO0309/HeadPoseEstimation-WHENet-yolov4-onnx-openvino/blob/main/demo_video.py). The graph includes normalization and returns yaw, roll, pitch.
- [Hempel et al., 6DRepNet](https://github.com/thohemp/6DRepNet), [LiteRT model and rotation convention](https://huggingface.co/litert-community/6DRepNet-HeadPose-LiteRT), [mlboydaisuke’s ONNX conversion](https://huggingface.co/mlboydaisuke/6DRepNet-HeadPose-OpenVINO). Headway decodes the six outputs in Rust.

## Configurable inference

Headway uses [Tencent ncnn 20261020](https://github.com/Tencent/ncnn/releases/tag/20261020) for optional Vulkan inference. The test bundle includes the Linux ncnn shared library and [its licence and third-party notices](https://github.com/Tencent/ncnn/blob/20261020/LICENSE.txt). The build uses [pnnx](https://github.com/pnnx/pnnx) to convert the MediaPipe model credited above, then translates three channel-padding operations to ncnn Padding. The optional local hybrid experiment uses the WHENet export credited above. Release builds exclude WHENet weights.
