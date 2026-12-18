# Linux joystick experiment

This optional Rust output tests whether a game can take absolute camera angles from a Linux controller. It does not emulate Tobii or TrackIR, use a physical tracker or change game settings.

Run `cargo run --locked -p head-joystick` from the repository root before starting a game. The controller starts centered. Press Enter to play the 18-second sequence, then type q and press Enter to disconnect. For one automatic run outside a game use `cargo run --locked -p head-joystick -- --replay`. Test while stationary. Check that the game has not assigned steering or other actions to the new axes before replaying.

The current user needs access to `/dev/uinput`. The process creates a virtual X/Y joystick with two inactive buttons for desktop classification. Closing the process removes it. No persistent rules or game files are installed.

## What to verify

1. Locate the entry named Head Motion Virtual Joystick in `/proc/bus/input/devices`. Check its event node with `udevadm info` for `ID_INPUT_JOYSTICK=1`. Observe only that node with `evtest`.
2. Run the replay. Expect X +7710 then −7710 and Y −5461 then +5461, each separated by zero. Right and up are positive camera angles. Full travel represents 85° yaw or 60° pitch. Linux can suppress unchanged values.
3. Check the game log for the device and both axes. Test the [camera movement criteria](../docs/TESTING.md#cab-direction-and-direct-delivery) separately. A device listing alone cannot verify camera response.

## Bazzite observations, 2026-12-18

- Native Linux with Steam already open recognized the device. evtest confirmed all eight changes including each return to zero. The node disappeared on exit. A single advertised trigger failed desktop classification on this system.
- Proton 10.0-4b in a temporary prefix returned the device name through its HID layer. No tracker process ran inside Proton.
- A temporary Flatpak build sandbox using Freedesktop Platform 25.08 could not open `/dev/uinput` with default permissions or `--device=input`. A diagnostic run with `--device=all` created the joystick. This broad permission needs review. No Flatpak was installed.
- The existing ETS2 profile has separate TrackIR activation, yaw and pitch mixes. Its prefix already references an OpenTrack client. Investigate direct head tracking first. If testing [SCS input mappings](https://modding.scssoft.com/wiki/Documentation/Engine/Advanced_input_configuration), obtain explicit consent, preserve a backup and provide undo. Do not assume the controller alone activates these mixes.
- ETS2 1.62.4.2 via native Steam and Proton 10.0 enumerated the idle Flatpak probe through DirectInput with X and Y alongside the wheel and stalks. TrackIR initialized separately. The existing Steam launch used HeadTrackBridgeSteamLauncher, so this run cannot establish standalone TrackIR compatibility. No bindings were edited or movement replayed in game. Camera response, driving controls, ATS and flight simulators remain untested.
- Reconnecting with the profile loaded changed the DirectInput instance identifier. ETS2 selected the new device as `ui_joy`. The probe was kept neutral and disconnected. Do not rely on a hardcoded identifier or replay in a menu.
- The live game loaded HeadTrack's NPClient64.dll. The Steam launch wrapper changed the previous OpenTrack client registration. TrackIR initialization in this run does not demonstrate a direct Linux interface. [HeadTrack](https://store.steampowered.com/app/4214760/) documents UDP input and FreeTrack output via a bridge. That would add an external dependency, so it is excluded from the standalone design.
