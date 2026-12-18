# Bring up native Tobii tracking in ETS2 and ATS under Proton

The target is the game's built-in Tobii menu and cab camera. Headway runs on Linux and supplies the runtime that the game's stock Windows Tobii DLL expects. Both inspected games ship the same x64 DLL, version `7.3.0.14`. Start with ETS2 and repeat the same checks with ATS once ETS2 recognizes the device.

The [standalone probe](../bridge/tools/tobii-probe.cpp) loads the original DLL from the game directory. It takes the same API initialization arguments as the installed ETS2 build, creates a normal Win32 window, and reports initialization, enablement, connection, and whether it receives changing poses. The monitor interface and rectangles it reports come from the Wine session actually running the probe. Exit code 0 means the DLL connected at least once, 1 means it never connected, and 2 means the probe could not start.

On the Windows machine, the probe loaded the installed ETS2 DLL and the real Tobii runtime connected in `window` mode. During a 20-second run the DLL returned 638 pose reads, of which 637 changed from the previous read. Explicit `tcp` selection stayed disconnected with the normal Windows runtime, where no TCP listener on 4455 was observed. This establishes a Windows baseline for the probe. **ETS2 device detection under Proton remains unverified.** See the standalone Proton results below.

On a second Windows run, the probe stayed connected and reported 641 pose reads. During that run, Windows exposed two distinct callback pipes named `client_streamengineservices_<probe-PID>_<suffix>` and one named `client_TOBIIPRP-IS5FF-<serial>_<probe-PID>_<suffix>`. These were matched to the probe PID by name. This observation establishes the pipe families the SDK used, with message contents and the role of each callback still unverified.

See the [protocol reference](TOBII-PROTOCOL.md) for the TCP header, TTP object IDs, SESP callback registration and pose layout.

## Proton 11 standalone results

The ETS2 DLL version `7.3.0.14` was loaded from the Steam install into a disposable Proton 11 prefix. The tracker input was a synthetic replay. The probe window was on the 8192 × 3456 display reported by Wine, and the TCP provider reported the same dimensions.

| Trial | Window selection | Explicit loopback TCP selection |
| --- | --- | --- |
| PR #1 provider | Both callbacks registered. The DLL never sent SESP Initialize. | Connected briefly, dropped after about 7 seconds and read no poses. |
| Provider with deferred pose events and a longer TCP idle timeout | The DLL sent SESP Initialize. Window selection still reported disconnected. | Stayed connected through the 20-second probe and read no poses. |
| Provider with deferred poses, longer TCP timeout and the earlier compatibility reply | Connected for the full 20-second trial. The DLL requested display info and started head poses. It read 1,170 poses with eight changes during synthetic replay. | The window route was the focus of this trial. |

The updated pipe provider waits for a successful Initialize reply before sending pose events. It uses the earlier capability layout for the Proton route and retains the Windows capture as a test fixture. The device-specific PRP marker was not used in the successful trial. The synthetic Proton client received movement and a return to neutral. In a live ETS2 launch the game initialized Tobii and requested head poses. It disconnected about 64 seconds later while both provider processes were still running. The TCP provider now preserves established connections across idle read timeouts and still rejects incomplete frames on timeout. A 90-second stock-DLL probe stayed connected and read 5,507 poses with eight changes. With that fix, a fresh ETS2 launch retained Tobii detection past the earlier failure point and the provider acknowledged pose packets. The cab stayed still during synthetic replay, including a comparison with TrackIR disabled. ATS hardware detection remains unverified.

## Cab movement investigation

TrackIR was restored to its original enabled value after the comparison. Disabling it for a temporary comparison did not make the cab respond. The active profile enabled head tracking with nonzero yaw and pitch multipliers. Auto Pause was already disabled in the game's Eye Tracking settings.

The installed DLL exposes separate entry points for the raw tracking stream and calculated camera view.

| Export | Diagnostic role |
| --- | --- |
| `TrackWindow`, `Update` | Select a tracking target and advance the SDK. |
| `GetLatestHeadPose` | Read the raw head pose. The probe received the expected ±20° yaw and ±10° pitch from the synthetic replay. |
| `IsPresent`, `GetLatestGazePoint` | Read presence and gaze independently of the raw pose. |
| `GetExtendedViewPaused`, `SetExtendedViewPaused`, `ResetExtendedViewDefaultHeadPose` | Inspect pause state or change the camera filter state. |
| `GetExtendedViewTransformation` | Read the calculated Extended View transformation. This is separate from the raw pose. |

The probe now reports how often the DLL reports presence and pause while connected. With Headway it read 1,167 poses and reported presence on 75 of 1,244 polls. It reported no paused polls. Refreshing presence events did not improve that count (73 of 1,244). A separate comparison with the pinned upstream middleware produced 83 of 1,243 presence polls without gaze and 77 of 1,242 with synthetic gaze. The upstream log confirmed both gaze and presence subscriptions and delivery of gaze events in the gaze trial. Raw pose movement remained available in all cases. These first comparisons encoded column 2 as `1`. The [Stream Engine bindings](https://docs.rs/tobii-sys/latest/src/tobii_sys/lib.rs.html#230-233) identify `1` as away and `2` as present. Changing only that value to `2` kept the stock DLL present for all 1,244 polls. It still returned 1,170 poses with the expected eight changes and reported no paused polls. The corrected value has been verified in the standalone probe. A temporary standalone check of `GetExtendedViewTransformation` also returned changing output during the same head-only replay. Its first two floating-point components ranged from approximately −0.284 to +0.284 and −0.183 to +0.183. The probe used a candidate output-buffer ABI for this call. The result supports testing the game's own Extended View setup and input validity next. It does not establish which DLL getter ETS2 uses to drive the cab or which settings ETS2 passes to it.

The game and probe both reached SESP Initialize, display information and head start. Both also sent request types `0x1a` and `0x32`. The current helper and the upstream reference answer these with status responses. The role of each request in ETS2's camera path remains unverified. In a fresh ETS2 launch with the corrected presence value, the hardware was detected and the game requested head poses. The cab stayed still during replay.

The [Star Citizen compatibility provider](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/tools/app/tobii-middleware-pipe-spy.c) uses the same pose layout and timestamp clock. Headway now sends pose frames only after the command session acknowledges head start, and suspends the associated callback stream at head stop. The isolated Proton client verified no frames before start, motion and neutral after start, and no new frames after stop. The stock ETS2 DLL test verified all four directions and the return to center, with 1,170 pose reads and presence on all 1,244 polls. A fresh ETS2 launch with these changes recognized Tobii and requested head poses. During the synthetic replay, Headway logged a successful non-neutral write to the game's pose callback and the player confirmed visible cab movement. The previous fresh launch with the presence correction alone did not move the cab. The physical tracker and ATS still need separate tests.

## Build the probe

From the repository root in an x64 Visual Studio developer prompt, build the standalone probe with the Windows SDK. Copy the resulting executable to the Linux test host. The game supplies its own DLL at runtime.

```bat
cl /nologo /std:c++17 /EHsc /O2 /MT /W4 /WX /Fetobii-probe.exe bridge\tools\tobii-probe.cpp
```

On Linux, build the same source with an x86-64 LLVM MinGW toolchain.

```bash
x86_64-w64-mingw32-clang++ -municode -std=c++17 -O2 -Wall -Wextra -Werror \
  -static bridge/tools/tobii-probe.cpp -lversion -luser32 -o tobii-probe.exe
```

For direct Proton runs, set `SteamGameId=0 PROTON_LOG=1` and give each process a separate `PROTON_LOG_DIR` under a temporary directory. Proton may redirect console output to `steam-0.log`. Use `runinprefix` in place of `run` to invoke the probe directly in the configured prefix.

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

Append `--verify-replay` to the probe invocation and start `cargo run --locked --example bridge_replay -- --native` while the probe is running. The check requires both signs of the reference yaw and pitch angles, a return to center after all four turns, and a connection at the end of the run.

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
2. From the repository, run `cargo run --locked --example bridge_replay -- --native` while in the cab. Check the commanded directions, center and recovery after the replay ends. Then test the physical tracker through Headway.
3. Use the in-game Tobii controls for sensitivity and recentering. When connecting live capture, verify the difference between physical head angles and Headway's already-scaled camera angles to avoid applying sensitivity twice.
4. Repeat in ATS using prefix ID `270880` and its own game directory and DLL. Run only one game output at a time because the experimental Headway adapters use one native pose receiver on UDP port 45872.

The initial acceptance criterion is native Tobii **head tracking** in both games. Matching Windows gaze-driven Extended View additionally requires delivering valid gaze points. Matching six-axis movement requires valid roll and translation as well. The current provider sends yaw and pitch with nominal depth and has no live TCP gaze stream. [Headway protocol and trial history](https://github.com/simondelacourt/tobii_5_linux/blob/main/docs/TOBII.md)

Stop the TCP terminal when finished. The pipe helper exits on its own.
