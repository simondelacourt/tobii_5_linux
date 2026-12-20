# Tobii runtime protocol used by the Headway provider

This is a partial interoperability reference for the bundled Win64 Tobii Game Integration DLL `7.3.0.14` in ETS2 and ATS. It describes the messages implemented by Headway and its upstream reference. The full vendor wire schema is unpublished in the public TGI API documentation, and ETS2 has accepted synthetic cab movement through this path under Proton 11. [Tobii TGI documentation](https://developer.tobii.com/pc-gaming/develop/tobii-game-integration/) · [Headway trials](TOBII.md#ets2-trials)

## Interfaces

The Windows game loads `tobii_gameintegration_x64.dll` and resolves `GetApi`. The inspected ETS2 build passes API major `7` and minor `3`. The game-facing interface is an in-process C++ ABI. Headway keeps the stock DLL under Proton and supplies the services behind it. The provider experiment uses TCP for tracker metadata and Wine named pipes for Stream Engine Services Protocol (SESP) messages and head pose. Physical USB capture is a separate interface. [Stock DLL probe](../bridge/tools/tobii-probe.cpp) · [Upstream architecture](https://github.com/njmill/tobii-linux/blob/main/docs/integrations/star-citizen-stock-tobii-runtime-architecture.md)

## TTP over TCP

Headway listens on `127.0.0.1:4455`. Each message starts with a 24-byte header of six big-endian unsigned 32-bit words. Read exactly 24 bytes, then read the payload length declared by the sixth word. The Headway receiver caps the total message size at 1 MiB. [TCP implementation](../src/tobii.rs)

| Byte offset | Word |
| --- | --- |
| 0 | Opcode. Request `0x51`, response `0x52`, stream event `0x53` |
| 4 | Sequence number. A reply echoes the request sequence |
| 8 | Kind. Headway emits `1` for replies and events |
| 12 | Object ID for a request or reply, stream ID for an event |
| 16 | Status. Headway emits `0` for success |
| 20 | Number of payload bytes, excluding the header |

Many implemented payloads begin with two zero bytes and then use tagged fields consisting of a one-byte tag, a big-endian 32-bit field length, and the field bytes. For example, Headway’s hello response to sequence `1` encodes a single tag `2` with the four-byte value `0x00010008`. [Response encoding](../src/tobii.rs)

```text
Header:  00000052 00000001 00000001 000003e8 00000000 0000000b
Payload: 0000 02 00000004 00010008
```

| Object or stream ID | Role in the reference implementation |
| --- | --- |
| `0x03e8`, `0x0640`, `0x076c` | Hello, query realm, open realm |
| `0x058c`, `0x06a4` | Device identity and model name |
| `0x0532`, `0x0546`, `0x05d2` | Various metadata and capability fields |
| `0x04b0` | Stream catalog |
| `0x0596`, `0x083e` | Display area and session metadata |
| `0x0672`, `0x0c62` | Additional runtime metadata seen in upstream’s working path |
| `0x04c4` | Subscribe. Headway handles the presence subscription |
| `0x0504`, `0x0500` | Presence and gaze stream IDs. Headway emits a synthetic availability event on presence. The current example has no live gaze output |

The port and object IDs describe the compatibility path. The successful Windows baseline exposed Stream Engine service and device-specific PRP callbacks, and no TCP listener on 4455 was observed there. [Upstream TCP reference](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/scripts/app/tobii-middleware-spy.py) · [Windows observations](TOBII-PROBE.md)

## SESP over named pipes

Headway serves `\\.\pipe\streamengineservices` under Wine. The registration read starts with a little-endian 32-bit channel ID, followed by a NUL-terminated callback name starting with `client_streamengineservices_`. Headway accepts channels `0x2711` through `0x2714`. It opens the callback pipe with write access and returns a distinct little-endian `u32` callback ID. In the Windows capture the IDs varied between connections. The initialize request carried `8` followed by the assigned pose callback ID, which Headway now checks before replying. Its fixture uses channel `0x2711` for commands and replies, and Headway uses `0x2712` for the pose event stream. On a command channel the DLL writes to the service pipe, and Headway returns the reply on the callback. [Pipe implementation](../bridge/src/bin/headway-provider.rs)

The discovery helper also implements `ETDefaultPIPE`, whose experimental reply is a 520-byte record. It contains two little-endian values of `1` at offsets 0 and 4 and `127.0.0.1` at offset 8, with the remaining bytes zero. It exposes `TOBII-127.0.0.1` and a synthetic `TOBIIPRP-IS5FF-…` marker. The successful Windows probe exposed a device-specific PRP callback. The [Windows startup capture](TOBII-WINDOWS-STARTUP.md) documents the PRP registration and initial `TPRP` exchanges. Headway’s PRP marker does not implement these messages. [Discovery encoder](../bridge/src/sesp.rs) · [Windows observations](TOBII-PROBE.md)

| Byte offset | SESP frame field |
| --- | --- |
| 0 | Four ASCII bytes `sesp` |
| 4 | Little-endian `u32` payload length |
| 8 | Little-endian `u32` equal to payload length XOR `0x70736573` |
| 12 | FlatBuffers payload. The root wrapper contains the sequence, message type and nested body |

The sequence in a command reply matches its request. The pipe reader can encounter multiple frames in one message. The implemented subset includes these exchanges. [SESP encoder and decoder](../bridge/src/sesp.rs)

| Request type | Reply or event type | Purpose |
| --- | --- | --- |
| 2 | 3 | Initialize |
| 9 | 10 | Get display information. The reply contains status, monitor ID string, pixel width and pixel height |
| 11 | 12 | List devices. Headway returns one synthetic device |
| 4 | 5 | Start head pose |
| 6 | 7 | Stop head pose |
| — | 8 | Pose sample on the pose callback pipe |

The type 8 body contains 12 fields in order. There are two 32-bit timestamp words, high then low, followed by three position floats in millimetres and three rotation floats in radians. Headway maps rotation X/Y/Z to pitch/yaw/roll and follows those with four 32-bit validity fields, one for position and one for each rotation axis. Its prototype uses `GetTickCount64() * 1000` for the timestamp, a nominal depth of 600 mm and angles from the Linux sender. The helper accepts yaw and pitch via `HM01` or six axes via `HM02` on localhost UDP port 45872. It adds relative depth to the nominal distance and converts degrees to radians. The stock DLL receives the SESP event. [Upstream pipe reference](https://github.com/njmill/tobii-linux/blob/4f3c94f09dc82d900e105f39e1fde34ad0fc3c17/tools/app/tobii-middleware-pipe-spy.c) · [Headway UDP format](../bridge/README.md#wire-format-and-limitations)

## What is confirmed in each environment

- **ETS2 under Proton with Headway.** The previous trials observed TTP metadata queries and callback pipe creation. An earlier build received a SESP start request and briefly logged initialization before disconnecting. The latest documented trial ended at **No hardware**.
- **Stock DLL on Windows with the vendor runtime.** The standalone probe connected through normal window selection and received poses. Windows exposed two Stream Engine callbacks and one device-specific PRP callback containing the probe PID. These observations identify endpoint families. They do not reveal the vendor payloads or prove that the DLL uses the same path under Proton.
- **ETS2 on Windows with the vendor runtime.** The player confirmed that the native Tobii setup works in the game. A PID-correlated endpoint observation found two distinct `client_streamengineservices_<game-PID>_<suffix>` pipes and one `client_TOBIIPRP-IS5FF-<serial>_<game-PID>_<suffix>` pipe during game startup. The sampled loopback connections contained no TCP 4455 traffic. This confirms the same two pipe families in the actual game process as in the standalone probe. The observation did not include pipe payloads or establish which callbacks are required for device recognition.
- **Decoded Windows startup.** The [capture comparison](TOBII-WINDOWS-STARTUP.md) records the dynamic SESP callback IDs and initialize frames plus the first four `TPRP` request/reply pairs. The raw capture stays local.
- **Headway’s implementation.** The synthetic client exercises separate callback registrations, SESP initialization, and pose exchange. The first in-game acceptance gate is the built-in Tobii menu reporting a device. See the [Proton test and log comparison](TOBII-PROBE.md).
