# Head tracking through Proton

## ETS2 launch check, 2026-12-18

Tested ETS2 1.62.4.2 on Bazzite with native Steam, Proton 10.0 and a 5120 × 2160 display at 125%. This was a device initialization check. The cab camera was not tested.

- With the HeadTrack launch wrapper active, the game loaded HeadTrack's NPClient64.dll.
- After removing that launcher and restoring the previous client registration, the same game loaded OpenTrack's NPClient64.dll. The OpenTrack process was also running. Both launches logged the same TrackIR initialization message.
- The active profile reads TrackIR activation, yaw and pitch via separate inputs. No bindings were changed. The [joystick experiment](../joystick/README.md) showed why controller enumeration alone is insufficient.

To reproduce, start the game and check the new game.log.txt for the TrackIR initialization line. Compare the loaded NPClient64.dll path in the game's Linux process mappings with the NPClient Location registration in the prefix. Record the actual client, running helpers and observed motion separately. A log message alone cannot identify the provider.

## Where the interface sits

ETS2 polls a client in its own process. OpenTrack's [NPClient implementation](https://github.com/opentrack/opentrack/blob/master/contrib/npclient/npclient.c) obtains poses from a Windows mapping named FT_SharedMem. A Windows [file mapping object](https://learn.microsoft.com/en-us/windows/win32/memory/sharing-files-and-memory) and a Linux shared memory file with the same name are separate interfaces. We found no documented Proton API exposing that mapping directly to a Linux writer.

OpenTrack's [Wine output](https://github.com/opentrack/opentrack/blob/master/proto-wine/ftnoir_protocol_wine.cpp) starts a Wine helper. Its [build rules](https://github.com/opentrack/opentrack/blob/master/proto-wine/CMakeLists.txt) enable the helper-free variant for X-Plane builds without the Wine SDK. This does not establish a helper-free path for ETS2.

The [SCS SDK](https://modding.scssoft.com/wiki/Documentation/Engine/SDK/Telemetry) supports input plugins. A plugin loaded by the Windows game would still be a game-side component. We found no documented native UDP head-pose receiver in this ETS2 setup.

## Source-built receiver experiment

The [Rust bridge and test instructions](../bridge/README.md) demonstrate an alternative to the shared-memory path. The sender stays native. A locally compiled DLL reads loopback packets in a disposable Proton test client. This check required no registration changes and did not launch a game.

## Flatpak receiver setup

With the original release candidate, the Flatpak sent packets but ETS2 loaded the previously registered OpenTrack receiver. The first prototype DLL returned failure from NP_GetSignature, and ETS2 logged “Unable to get the DLL signature.” The previous path was restored. ETS2 then loaded the Headway receiver from C:/Headway/ under Proton 11 and logged “The dll signature does not match” when it returned Headway-specific identifiers. The next build reproduces OpenTrack’s two fixed text fields. A disposable Proton 10 test verified all 400 bytes, pose delivery and acknowledgments. ETS2 subsequently initialized Headway as TrackIR 5.00 under Proton 11. The loaded DLL path and checksum matched the Flatpak. OpenTrack was also running. At 49.770 seconds ETS2 reported a device data error, and the user confirmed that tracking stayed disconnected after switching back. The receiver socket disappeared. The exact trigger is unconfirmed. The revised receiver keeps a valid centered output through stale input and the host distinguishes a missing acknowledgment from first use.

### Focus recovery trial

The revised receiver passed a 2.8-second pause in polling under Proton 10 and 11.
It returned a valid neutral frame while no fresh sample was available, accepted
a new sender without restarting, and passed an explicit stop/start cycle.
The GTK test also withheld acknowledgments for over a second and verified the
status recovered without another setup prompt.

On the following ETS2 launch with Proton 11, the loaded Headway DLL matched
the installed Flatpak and TrackIR initialized at 11.341 seconds. The socket
disappeared and returned in the same game process during the focus test.
The prior data error did not recur in the first 73 seconds. The driver confirmed
that cab tracking resumed after Alt-Tab and that pitch was correct with
**Invert pitch** enabled.
OpenTrack was running separately. The game mapped Headway's DLL.

Use [Games](../concept/README.md#game-output) to opt in per prefix. The Flatpak uses the folder portal without a standing Steam filesystem permission. Keep the game closed until setup completes. Use the same dialog to restore the previous client. Previously approved game directories are matched by Steam ID. When the document portal reports that file locking is unsupported, the installer checks for changes to the Proton lock timestamp and registry before replacing the registry atomically. This does not exclude other writers, so keep Steam from launching the game during setup.

## Acceptance checks

Use a disposable prefix first. Verify both signs of yaw and pitch, neutral, sender loss and restart. Keep the existing game registration and user profile unchanged during experiments. Before claiming in-game support, verify the loaded provider, stop other pose senders and test the [cab movement checks](TESTING.md#cab-direction-and-direct-delivery). Record ATS and flight simulator results separately.
