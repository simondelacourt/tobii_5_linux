# Windows Tobii startup capture

The standalone probe loaded the Windows ETS2 copy of Tobii Game Integration DLL `7.3.0.14` and selected a real window. A process-local tracer recorded calls made by that DLL to the Stream Engine and device-specific PRP pipes. Capture stopped at the probe’s first `connected=1` status. Both runs connected. No device serial, callback suffix, session token, or full device metadata payload is reproduced here.

## Stream Engine services

The client writes registration to `\\.\pipe\streamengineservices` and reads the response on its corresponding callback pipe. These numbers are decoded from the captured bytes.

| Step | Client write | Callback read |
| --- | --- | --- |
| Register channel `0x2711` | 58 bytes beginning with little-endian `0x2711`, then callback name | 4 bytes, `10 00 00 00` in run 1 and `14 00 00 00` in run 2 |
| Register channel `0x2712` | 58 bytes beginning with little-endian `0x2712`, then callback name | 4 bytes, `11 00 00 00` in run 1 and `15 00 00 00` in run 2 |
| Initialize | 70-byte SESP frame, sequence 1, type 2 | 82-byte SESP frame, sequence 1, type 3 |

The initialize request’s two body values were `[8, 17]` and `[8, 21]`. In each run the second value was exactly the value returned for the `0x2712` registration. The captured type 3 reply had only body slots 8, 9 and 13 present, using zero-based indexes. There was no SESP display-info request during either captured startup window.

**Comparison with Headway.** The old helper returned `1` for both registrations. Headway now allocates a distinct ID for each callback, checks that the initialize request names an active pose callback, and preserves the observed type 3 capability fields in a reference fixture. The Proton helper uses the earlier capability layout that let the stock DLL start head poses in the [standalone trial](TOBII-PROBE.md#proton-11-standalone-results). The new synthetic test registers both callbacks before initialize and echoes the assigned pose ID. The byte-level test compares the request and response against the captured SESP frames.

## Device-specific PRP

In each run the DLL opened `\\.\pipe\TOBIIPRP-IS5FF-<serial>` and created a corresponding callback pipe.

1. The client wrote a 69-byte registration starting with little-endian `1`, followed by the callback name. The callback returned `01 00 00 00`.
2. The client wrote an additional four-byte value. It differed between runs. The callback returned a 108-byte record containing a `prp-internal://` URI. Its first four bytes also differed between runs.
3. The client and service then exchanged four request/reply pairs using frames that begin with ASCII `TPRP`. All eight frames in both captures had a little-endian payload length at offset 4 and `length XOR 0x50525054` at offset 8. The 12-byte header is excluded from the length.

| Sequence | Request type and frame length | Reply type and frame length | Request item value |
| --- | --- | --- | --- |
| 1 | 9, 228 bytes | 10, 712 bytes | — |
| 2 | 5, 44 bytes | 6, 92 bytes | 1 |
| 3 | 5, 44 bytes | 6, 132 bytes | 18 |
| 4 | 5, 44 bytes | 6, 84 bytes | 8 |

The values `1`, `18` and `8` also occur in their respective replies. Their vendor-defined meaning is unverified. For example, the first observed type 5 request has this 12-byte header and 32-byte payload. There are no device identifiers in this example.

```text
54 50 52 50 20 00 00 00 74 50 52 50
0c 00 00 00 02 00 00 00 05 00 00 00 04 00 00 00
08 00 00 00 01 00 00 00 04 00 00 00 00 00 00 00
```

**Comparison with Headway.** The Rust helper exposes a PRP-named marker pipe, but the marker currently closes after accepting a connection. It does not answer this registration or these `TPRP` requests. Headway’s experimental compatibility path uses TCP metadata and SESP instead, so the Windows trace establishes a second provider path and does not prove that the DLL requires PRP on Proton.

## Verification still needed

Compare the existing provider and the stock-DLL probe in a shared Proton prefix. The Windows capture supplies a concrete comparison for the SESP registration and initialize exchange. If the stock Proton DLL instead selects the PRP marker and attempts registration, the PRP transcript provides an independent test target. The Windows capture and byte-level tests verify the reference exchange. ETS2 device recognition under Proton remains unverified.
