# Bring up native Tobii tracking in ETS2 and ATS under Proton

The target is the game's built-in Tobii menu and cab camera. Headway runs on Linux and supplies the runtime that the game's stock Windows Tobii DLL expects. Both inspected games ship the same x64 DLL, version `7.3.0.14`. Start with ETS2 and repeat the same checks with ATS once ETS2 recognizes the device.

The [standalone probe](../bridge/tools/tobii-probe.cpp) loads the original DLL from the game directory. It takes the same API initialization arguments as the installed ETS2 build, creates a normal Win32 window, and reports initialization, enablement, connection, and whether it receives changing poses. The monitor interface and rectangles it reports come from the Wine session actually running the probe. Exit code 0 means the DLL connected at least once, 1 means it never connected, and 2 means the probe could not start.

On the Windows machine, the probe loaded the installed ETS2 DLL and the real Tobii runtime connected in `window` mode. During a 20-second run the DLL returned 638 pose reads, of which 637 changed from the previous read. Explicit `tcp` selection stayed disconnected with the normal Windows runtime, where no TCP listener on 4455 was observed. This establishes a Windows baseline for the probe. **ETS2 device detection under Proton remains unverified.** The stock-DLL probe has yet to be run under Proton.

On a second Windows run, the probe stayed connected and reported 641 pose reads. During that run, Windows exposed two distinct callback pipes named `client_streamengineservices_<probe-PID>_<suffix>` and one named `client_TOBIIPRP-IS5FF-<serial>_<probe-PID>_<suffix>`. These were matched to the probe PID by name. This observation establishes the pipe families the SDK used, with message contents and the role of each callback still unverified.

See the [protocol reference](TOBII-PROTOCOL.md) for the TCP header, TTP object IDs, SESP callback registration and pose layout.

## Build the probe

From the repository root in an x64 Visual Studio developer prompt, build the standalone probe with the Windows SDK. Copy the resulting executable to the Linux test host. The game supplies its own DLL at runtime.

```bat
cl /nologo /std:c++17 /EHsc /O2 /MT /W4 /WX /Fetobii-probe.exe bridge\tools\tobii-probe.cpp
```

## 1. Start the existing Headway provider

Use the Windows game build under Proton. Close the game while running the standalone probe. Run this from the Headway repository on Linux, using the same Rust toolchain as the project's existing Proton experiment. Install its `rust-src` component if needed. [Headway build instructions](https://github.com/simondelacourt/tobii_5_linux/blob/main/bridge/README.md)

```bash
RUSTC_BOOTSTRAP=1 \
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" \
cargo build --manifest-path bridge/Cargo.toml --release --locked --offline \
  --target x86_64-pc-windows-msvc \
  -Zbuild-std=core -Zbuild-std-features=compiler-builtins-mem \
  --bin headway-provider
```

In one terminal, start the TCP provider and leave it open during the trials. Use the tracking display's pixel dimensions in place of `1920x1080`. Use a free loopback TCP port 4455.

```bash
cargo run --locked -p head-motion --example tobii_provider -- 1920x1080 2>&1 | tee /tmp/headway-tobii-tcp.log
```

Use these variables in the other terminals. Adjust the library locations, the runner directory, and the probe location for your system. Steam's **Properties → Compatibility** shows the runner selected for the game. A non-default Steam library may hold the game and its `compatdata` directory.

```bash
export STEAM_COMPAT_CLIENT_INSTALL_PATH="$HOME/.local/share/Steam"
game_library="$STEAM_COMPAT_CLIENT_INSTALL_PATH"
export STEAM_COMPAT_DATA_PATH="$game_library/steamapps/compatdata/227300"
proton="$STEAM_COMPAT_CLIENT_INSTALL_PATH/steamapps/common/Proton 11.0/proton"
dll="$game_library/steamapps/common/Euro Truck Simulator 2/bin/win_x64/tobii_gameintegration_x64.dll"
probe="$HOME/Downloads/tobii-probe.exe"
helper="$PWD/bridge/target/x86_64-pc-windows-msvc/release/headway-provider.exe"
```

Start the pipe helper in one terminal. It is the part of Headway that creates the Wine named pipes. It exits itself after 120 seconds. Restart it before a new trial if it has expired.

```bash
HEADWAY_PIPE_TRIAL=1 "$proton" run "$helper" 2>&1 | tee /tmp/headway-tobii-pipe.log
```

In another terminal with the same variables, run each mode in its own process. Save the provider logs per run if you need to compare their events.

```bash
"$proton" run "$probe" "Z:$dll" window | tee /tmp/headway-tobii-window.log
"$proton" run "$probe" "Z:$dll" tcp | tee /tmp/headway-tobii-direct.log
```

Use the probe window on the display where the tracker is mounted. Keeping it on the primary display makes the first test comparable with the existing helper, which reports primary-display dimensions. The direct TCP mode is only a comparison for the natural window-selection path. It does not configure the simulator.

## 2. Determine where device recognition stops

| Observation | Next check |
|---|---|
| The probe cannot initialize the API | Check the DLL path, version and runner first. This occurs before provider discovery. |
| The TCP probe reaches metadata and the pipe helper accepts callbacks, but both modes remain at `connected=0` | Log the SESP registration channel, successful or failed callback acknowledgement, subsequent reads, frame validation, decoded command and response write result. In particular, check for initialize `2 → 3`, display info `9 → 10` and device list `11 → 12`. Capture message types, lengths and Win32 errors. This distinguishes a pipe that closes after registration from a reply the DLL rejects. |
| TCP connects and window selection stays at `connected=0` | Compare the display-info reply against the probe's monitor interface. The reference normalizes the Wine monitor device ID by replacing `#` with `\` and uppercasing it. Report the associated monitor's width and height from its rectangle. Use the same display and geometry for the TCP `0x0596` reply. Change display identity and dimensions independently so each result is attributable. |
| Window selection connects, but the game still reports “No hardware” | Launch with a fresh pipe helper in the **game's** prefix and check the game's `game.log.txt` alongside the provider log. Compare registration, metadata and connection lifetime with the probe. Use one head-tracking output for this test. If testing with `g_trackir` disabled, restore the original value afterwards. |
| The game detects Tobii, but the cab stays still | Compare the head-pose start request and response `4 → 5`, the pose callback channel, and event type `8`. Feed synthetic yaw and pitch via Headway's existing replay. Check the probe's `pose_reads` and `pose_changes`, then confirm motion in the cab. |

If the two probes behave differently, start with the difference they expose. The current Rust helper hardcodes `DEFAULT_MONITOR` and primary-screen dimensions in its SESP display response. The upstream implementation derives these fields from Windows display enumeration. The current synthetic client also generates its own registration and command frames. Passing that fixture shows the Rust endpoints can exchange frames. The stock DLL probe exercises the actual client parser and device selector. [Headway provider](https://github.com/simondelacourt/tobii_5_linux/blob/main/bridge/src/bin/headway-provider.rs) · [Reference display binding](https://github.com/njmill/tobii-linux/blob/main/docs/recon/star-citizen-stock-dll-discovery.md#display-binding)

## 3. Verify the in-game experience

1. Restart the helper and launch ETS2 normally with the same Proton version. Confirm the Tobii menu recognizes hardware. Confirm the `[Tobii] Initializing device` line appears without a cycle of disconnects.
2. From the repository, run `cargo run --locked --example bridge_replay` while in the cab. Check the commanded directions, center and recovery after the replay ends. Then test the physical tracker through Headway.
3. Use the in-game Tobii controls for sensitivity and recentering. When connecting live capture, verify the difference between physical head angles and Headway's already-scaled camera angles to avoid applying sensitivity twice.
4. Repeat in ATS using prefix ID `270880` and its own game directory and DLL. Run only one game output at a time because the experimental Headway adapters share UDP port 45871.

The initial acceptance criterion is native Tobii **head tracking** in both games. Matching Windows gaze-driven Extended View additionally requires delivering valid gaze points. Matching six-axis movement requires valid roll and translation as well. The current provider sends yaw and pitch with nominal depth and has no live TCP gaze stream. [Headway protocol and trial history](https://github.com/simondelacourt/tobii_5_linux/blob/main/docs/TOBII.md)

Stop the TCP terminal when finished. The pipe helper exits on its own.
