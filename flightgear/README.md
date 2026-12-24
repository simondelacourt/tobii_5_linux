# FlightGear pilot view

The Headway add-on works with FlightGear's generic UDP input. Select FlightGear in Headway before starting tracking. This mode uses only the Tobii. Cockpit lean and head roll can be enabled independently. Start with roll off. Depth requires valid eye positions at recenter. Headway sends no gaze data.

For Flatpak FlightGear on Linux, run this from the repository root or a folder containing the extracted Headway add-on. The simulator gets read-only access to that folder for this launch.

```sh
addon="$(realpath flightgear/Headway)" # use realpath Headway for the extracted zip
flatpak run --filesystem="$addon:ro" org.flightgear.FlightGear \
  --addon="$addon" --generic=socket,in,120,127.0.0.1,5548,udp,headway
```

For native FlightGear, enable the exported Headway folder through Add-ons and use the same generic argument in Additional Settings. Use only one copy of the add-on. The default pilot view is view 0. Start tracking after the aircraft loads. The add-on captures the current seat on its first packet. Stop tracking before adjusting the seat manually. After a gap of about half a second it restores that reference. Removing both launch options disables the integration.

## Reproduce the local comparison

The optional readback protocol is only for a parked aircraft test. It sends view properties to localhost. Run the following in a separate terminal from the project root, with no other flight or Headway output active. Adjust the FlightGear data directory for your installation.

```sh
dir=$(mktemp -d)
cp -R flightgear/Headway "$dir/"
cp flightgear/headway-report.xml "$dir/Headway/FGData/Protocol/"
flatpak run --command=fgfs --filesystem="$dir/Headway:ro" org.flightgear.FlightGear \
  --fg-root="$HOME/.fgfs/fgdata_2024_1" --disable-launcher --disable-save-on-exit \
  --disable-sound --disable-fullscreen --geometry=1280x720 --aircraft=c172p \
  --airport=PHNL --on-ground --freeze --addon="$dir/Headway" \
  --generic=socket,in,120,127.0.0.1,5548,udp,headway \
  --generic=socket,out,120,127.0.0.1,5549,udp,headway-report
```

Once parked in the pilot view, this command moves the camera.

```sh
cargo test --release --locked --manifest-path concept/Cargo.toml flightgear_readback -- --ignored --nocapture
```

The test checks all six offsets and recovery after a timeout. It then uses 30 Hz triangular yaw input to 12° and back, following the supplied Flight Lab comparison. The slow trial runs once. Moderate and fast trials run three times, alternating directions. Each starts with fresh filters. The user dead zone and curve are zero, small-angle gain is one and smoothing is 55 ms. Headway retains its internal stabilization. The test drives the filter and sender directly, with intermediate updates at 16 and 32 ms. It samples the simulator's reported angles and excludes cameras, inference and display. Median readback times depend on simulator FPS. The recorded Kinect data used for the separate offline comparison was unavailable.
