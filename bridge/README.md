# Experimental Proton receiver

For the separate Rust provider targeting games with built-in Tobii support, see [the provider experiment](../docs/TOBII.md#rust-provider-experiment). The Flatpak does not include that experiment.

A native Linux process sends synthetic head poses to a small Rust DLL loaded in a Win64 test client. No standalone Windows tracker, OpenTrack, tracker hardware or game registration is needed for this test. The test client stands in for a game. The [Games dialog](../concept/README.md#game-output) offers experimental, reversible setup for a selected game. The test executable stays outside the package.

## Reproduce from the repository root

Tested on x86-64 Bazzite with Rust 1.94.0, installed rust-src, Rust's bundled linker and native Steam's Proton 10.0. The bridge has a separate Cargo workspace so the native build stays independent. The cross-build uses the experimental Cargo build-std facility. The local bootstrap setting applies only to this build, and can be omitted on an appropriate nightly toolchain. No Windows SDK or precompiled Windows target libraries are required.

```sh
RUSTC_BOOTSTRAP=1 \
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" \
cargo build --manifest-path bridge/Cargo.toml --release --locked --offline \
  --target x86_64-pc-windows-msvc -Zbuild-std=core -Zbuild-std-features=compiler-builtins-mem

probe=$(mktemp -d)
STEAM_ROOT="$HOME/.local/share/Steam" PROBE_DIR="$probe" \
  cargo test --locked --test proton -- --ignored --nocapture
```

The test creates a fresh prefix under the temporary directory and refuses to reuse it. Its report is in `$probe/prefix/pfx/drive_c/head-motion-test.log`. Keep the test port free and stop any other replay before starting. The temporary prefix can be discarded after the test. The Win64 executable is a test fixture only. Neither artifact is installed by these commands.

## What passed on 2026-12-18

The test program imported NPClient64.dll from its own build directory under Proton 10.0. A native Rust test sent all nine two-second poses, including ±20° yaw and ±10° pitch. The client checked the returned angles, status and checksum. It also checked a missing sender, receiver restart, a new sender, recentering and loss of input while turned. The host bound the port again after exit. The client and library share the frame definition and checksum routine, so this is a transport and behavior check. Independent validation against a real game is still required.

## Wire format and limitations

The TrackIR receiver listens on UDP 127.0.0.1 port 45871. Native Tobii uses port 45872. Both accept 20-byte HM01 and 36-byte HM02 packets. The four-byte ASCII version precedes a little-endian u64 Unix timestamp in milliseconds and little-endian f32 yaw and pitch in degrees. HM02 appends four f32 values for roll in degrees and X, Y, Z in millimetres relative to center. Positive translation is right, up and away from the screen. HM01 implies zero roll and translation. Packets more than 250 ms old, future timestamps, invalid angles and old versions are discarded. While transmission is active, missing or expired packets yield a valid centered frame. Stopped transmission still reports disabled. The probe checks a 2.8-second pause in polling and subsequent recovery without a restart. This is a fixed, unauthenticated loopback port. Other local processes could send poses. Only one receiver can listen at a time.

The [native replay](../examples/bridge_replay.rs) can send the same sequence manually with `cargo run --locked --example bridge_replay`. It transmits locally even if no receiver is running.

The adapter implements the basic NPClient polling path for all six axes. NP_GetSignature returns the two fixed protocol strings used by OpenTrack. Encrypted profiles remain unsupported. Each poll of a fresh local packet sends a four-byte HMOK acknowledgment to the sender. The UI expires connectivity after 750 ms. A client requiring encryption may reject it. ETS2 initialized the Flatpak receiver under Proton 11. The driver confirmed focus recovery and pitch direction in ETS2. Other games still need verification. Any game test must preserve the existing client registration and have a rollback path. See [Proton investigation](../docs/PROTON.md) and [source credits](../ATTRIBUTION.md).
