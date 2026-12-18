# AI assistance

OpenAI Codex drafted the initial roadmap, design, research summaries, development tasks, testing and release plans, and the attribution and AI disclosure documents under maintainer direction. Codex also helped adapt and test a separate Zig prototype. Codex generated the standalone Rust and GTK4 concept, including the preview artwork drawn in code, and tested its simulated interactions on a virtual display.

Codex extracted the preview response into a Rust library and generated the synthetic replay example and regression tests. The sequence was checked against the documented angles. Codex generated the optional Linux joystick probe and tests. Linux event values and Proton device detection were checked separately from game camera movement.

Codex implemented the native Rust datagrams, experimental DLL, test client and Proton integration test. The test passed in a disposable prefix. Game acceptance and redistribution review remain open.

Codex integrated GTK with the native sender and optional prototype input. Live packet reception was checked with hardware. Synthetic GTK output was tested in the isolated Proton client.

Update this record as the project changes. Describe which code, tests, documentation, assets or packaging used generated material, its approximate extent and the review performed. Record upstream sources independently in [Credits](ATTRIBUTION.md).

Before submitting to Flathub, check the [current policy](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy) and identify which generated material is included in the application or its packaging. The maintainer handles the manifest and submission independently.

Codex adapted the published Linux TTP reader to Rust and implemented YuNet inference, smoothing, placement and calibration. Hardware checks measured cadence and aggregate detections. Synthetic observations exercised dropout and calibration. Real turn accuracy and in-game behavior remain unverified. See [credits](ATTRIBUTION.md).

Codex implemented the offline MediaPipe conversion, native Rust 3D orientation fit and calibration rejection tests. Conversion parity was checked on synthetic tensors.

Codex drew the Headway SVG icon and implemented GTK branding, desktop metadata, the GitHub test bundle script and the Actions workflow. No Flathub submission manifest is included.

Codex added the per-game Proton setup and rollback flow, NPClient compatibility fields based on the published OpenTrack source and loopback acknowledgments. Setup tests use disposable game directories.

Codex ported the head-tracking subset of njmill/tobii-linux’s TCP middleware and SESP pipe provider to Rust and added synthetic Linux and Proton tests. See [credits](ATTRIBUTION.md#experimental-tobii-provider).
