# Built-in Tobii support under Proton

Headway should provide the same calibrated head movement through the game's
existing Tobii integration. Keep the current output available for comparison.
The experimental Rust provider delivers poses to a synthetic Wine client.
The earlier startup trials below stopped at hardware detection. The updated provider later reached [synthetic cab movement in ETS2](TOBII-PROBE.md#cab-movement-investigation).

## Evidence

[Tobii's integration overview](https://developer.tobii.com/pc-gaming/develop/tobii-game-integration/)
describes a client API built on Stream Engine. It does not specify the local
provider protocol. [Tobii's ETS2 guide](https://help.tobii.com/hc/en-us/articles/360007831254-Euro-Truck-Simulator-2)
describes the in-game controls. Neither establishes Linux provider support.

[njmill's Star Citizen notes](https://github.com/njmill/tobii-linux/blob/main/docs/integrations/star-citizen-stock-tobii-runtime-architecture.md)
report discovery over loopback TCP and Wine named pipes. That game reportedly
uses a pipe for head poses. TCP alone may be insufficient. This reference
documents work involving binary analysis. We ported the head-tracking subset of the published provider to Rust. See
[credits and modifications](../ATTRIBUTION.md#experimental-tobii-provider).

## ETS2 observation, 2026-12-18

The installed Windows game lists `bin/win_x64/tobii_gameintegration_x64.dll`.
Only the filename was checked. The startup log reported both `g_tobii` and
`g_trackir` enabled. The latter uses a separate interface.

With the game closed, run `cargo run --locked -p head-motion --example tobii_discovery`.
Wait for the listening message before launching the game normally. Skip the
experiment if another service owns the port. The listener binds IPv4 loopback
TCP port 4455 for at most 60 seconds. It closes the first connection immediately,
without reading or sending data. It cannot provide tracking during this test.

In one run the listener exited on a connection at 21 seconds, about 17 seconds
after requesting launch through Steam. The game log had reached input setup.
The user reported that the game still indicated no hardware.

On a second run a full 60 seconds with ETS2 closed yielded no connections.
A connection arrived 15.6 seconds after the launch request. Further connections
arrived while the game was running. A separate socket metadata check saw the
client in FIN-WAIT-2 with inode 0. No owner could be identified. No payloads
were read or sent. The timing suggests a discovery attempt but does not
establish which process initiated it. Neither run tested a handshake, device
enumeration, stream subscriptions or cab movement.
ATS and other titles remain untested.

## Process matching on Linux

With a known client already running, append `-- PID` to the example command,
substituting its numeric process ID. This is useful for retries. The example
compares the accepted connection's client address and port with the kernel
TCP table and checks the corresponding socket inode against that PID's file
descriptors. It reads no network payloads. A match establishes ownership at
the time of the check. It cannot establish the protocol used.

In separate synthetic trials the example matched a client that held its socket
open for 50 ms and 10 ms. An immediate close returned unknown. These are
observations, not a timing guarantee. A short connection or a Wine process
owning the socket on the game's behalf can still make this inconclusive.

### ETS2 process match

On the third launch (16:26:52 local time), the second accepted connection
matched a live client socket held by `eurotrucks2.exe` on IPv4 loopback TCP
port 4455. The first connection and a later retry had no conclusive match.
A further wait timed out and no listener remained. No traffic contents were
read or sent. The game log showed both tracking options enabled and the
separate TrackIR signature rejection.

This confirms socket ownership for one connection. It does not identify the
calling library, the protocol, or the transport for head poses. The port is a
candidate for provider discovery. Device recognition remains unverified.

## Optional header check

The default experiment still reads no stream data. For an explicitly approved
header check, use `cargo run --locked -p head-motion --example tobii_discovery -- PID --header`
with the current game PID. Only a matching socket is eligible. The probe reads
up to 24 bytes with a 500 ms read timeout. It reports the candidate object ID
and declared length for a request opcode. It never reads the payload, writes
a reply or saves raw bytes. A match suggests framing, not device support.
An empty connection may be a reachability check.

The [reference middleware](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/app/tobii-middleware-spy.py)
uses six big-endian words. Its capabilities include captured device data.
Use synthetic fixtures and review each response's provenance independently.

### Header trial, 2026-12-18

During a new ETS2 session, eight one-shot attempts and four immediate-accept
retries observed local connections without a PID match. A continuous listener
then observed three more connections with no match and zero queued bytes at
inspection. In two further metadata-only checks the peer closed its write side
(POLLRDHUP) with zero unread bytes (FIONREAD). No headers or payloads were
read and no replies were sent. The listener was stopped.

The earlier PID match establishes socket ownership only for that earlier
connection. These observations are consistent with a reachability check.
They do not establish that ETS2 uses the candidate header format, or that it
requires a named pipe. Repeating the same TCP-only check is unlikely to
resolve the question.

## Rust provider experiment

Use the [stock Tobii DLL probe](TOBII-PROBE.md) to compare the Windows baseline with provider discovery under Proton. The [protocol reference](TOBII-PROTOCOL.md) documents the messages Headway implements.

The native [TCP example](../examples/tobii_provider.rs) handles discovery,
device metadata, display geometry and a software availability event on loopback.
It advertises the reference stream catalog for compatibility but does not
produce gaze or image streams. A presence event indicates the service is
available, not that a face was detected. The serial is synthetic.

The [Wine helper](../bridge/src/bin/headway-provider.rs) creates the discovery
and Stream Engine service pipes. A callback pipe transports SESP commands and
pose frames. A shared receiver consumes Headway's existing HM01 packets only
while a pose channel is open. Multiple callbacks can share a single sample.
The helper uses nominal 600 mm depth and zero roll and translation. No vendor
DLL is installed. There is no automatic prefix selection or Flatpak integration.
The helper and the experimental TrackIR receiver compete for the same UDP port.
Test one output at a time. An HMOK reply shows transport activity only.

### Verification

Run the [cross-build](../bridge/README.md#reproduce-from-the-repository-root)
before the isolated tests. For example, on a host with native Steam and
Proton 11 installed, run from the project root:

```sh
cargo test --locked -p head-motion --lib tobii::tests
unshare --user --map-root-user --net bash -ec '
  ip link set lo up
  HEADWAY_PROTON=11 STEAM_ROOT="$HOME/.local/share/Steam" PROBE_DIR="$(mktemp -d)" \
    cargo test --locked --test proton isolated_tobii_provider -- --ignored --nocapture
'
```

The test creates a fresh prefix, opens the named pipes, requests initialization,
display information and a device list, then sends +30° yaw and −15° pitch from
Linux. The Wine client checks both angles in radians and the timeout to neutral.
This passed with Proton 10 and 11. Proton 11 logged an AMD DLL copy warning
while preparing the disposable prefix. The test completed successfully.

For a time-limited development check start the native example with the display
size as its argument, e.g. `cargo run --example tobii_provider -- 5120x2160`.
Use the game's matching Wine runner in the same prefix to start the built
`headway-provider.exe` with `HEADWAY_PIPE_TRIAL=1`. The helper exits after
120 seconds. Stop the TCP example separately. No installation or registration
is needed. Trial output contains event types and object IDs, no request bodies.
Do not use the test mode variable `HEADWAY_PIPE_TEST` in a game prefix.

### ETS2 trials

With both transports running on Proton 11, ETS2 sent the TTP hello, realm
and metadata queries. The first version received SESP start requests. The game
logged repeated Tobii initialization and disconnection roughly one second
apart. Adding metadata and sharing the UDP receiver opened the pose channel
but the user still saw no hardware, including on a fresh game launch.

We subsequently corrected the model fields, device flags, geometry, stream
catalog and idle timeout against the startup options of the pinned upstream
project. Five generated payloads matched the reference byte for byte
(0x546, 0x4b0, 0x532, 0x5d2 and 0x83e). The regression test stores only
fingerprints. These tests do not establish device recognition or cab movement.

The corrected build was active on a fresh ETS2 launch at 16:48:56 local time.
The game requested hello, realm, device, model, session and display metadata.
The helper accepted pose callback pipes. No SESP start command or Tobii
initialization was observed during startup. The user confirmed **no hardware**
in the menu. The separate TrackIR signature rejection remained in the log.
No live camera or cab-motion test was performed. ATS remains untested.

The next diagnostic should distinguish a registration followed by immediate
closure from a command rejected by the parser. Compare the command channel
and display identification with the reference before changing the TCP replies
again. Neither an open callback nor a valid length proves client acceptance.
Avoid concurrent changes to capability, display and transport settings so
a regression can be attributed to one change.

## Preserve tracking quality

Keep the existing IR frames, face detection, 468 landmarks, 3D fit, centering,
calibration, three-frame median, adaptive smoothing and loss recovery.
[Capture](../concept/src/capture.rs) returns fractions of calibrated travel.
[Motion](../concept/src/motion.rs) maps those to game angles. Neither value
can be assumed to be a physical head angle. Verify units and signs before
conversion. Apply sensitivity in one place to avoid amplifying turns twice.

Use identical timestamped motion samples for both outputs. Compare stationary
jitter, response delay, slow downward pitch, yaw during pitch, fast turns,
recenter and face loss. Keep camera processing independent of client stalls.
Require the existing preview and fallback output to behave identically. Check
the actual cab view separately. No images or live pose recordings are needed
for discovery.
