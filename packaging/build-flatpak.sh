#!/usr/bin/env bash
# GitHub test builds only. Run from the repository root on x86_64 Linux.
set -euo pipefail

id=io.github.simondelacourt.Headway
runtime=org.gnome.Platform/x86_64/50
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/app"
files="$app/files"
version=1.24.4
archive="onnxruntime-linux-x64-$version.tgz"

cargo build --locked --release --manifest-path concept/Cargo.toml
# Build the game-side receiver from Rust source with the bundled linker.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
RUSTC_BOOTSTRAP=1 cargo build --locked --manifest-path bridge/Cargo.toml --release --lib --bin headway-provider \
    --target x86_64-pc-windows-msvc -Zbuild-std=core -Zbuild-std-features=compiler-builtins-mem
curl --fail --location --retry 3 --silent --show-error \
    "https://github.com/microsoft/onnxruntime/releases/download/v$version/$archive" -o "$work/$archive"
echo "3a211fbea252c1e66290658f1b735b772056149f28321e71c308942cdb54b747  $work/$archive" | sha256sum --check
tar -xzf "$work/$archive" -C "$work"
ort="$work/onnxruntime-linux-x64-$version"
mkdir -p "$files/lib" "$files/share/licenses/$id" "$app/var" dist
install -Dm755 "${CARGO_TARGET_DIR:-concept/target}/release/headway" "$files/bin/headway"
install -m755 "$ort/lib/libonnxruntime.so.$version" "$files/lib/libonnxruntime.so.1"
install -m755 "$ort/lib/libonnxruntime_providers_shared.so" "$files/lib/"
install -Dm644 "${CARGO_TARGET_DIR:-bridge/target}/x86_64-pc-windows-msvc/release/NPClient64.dll" "$files/lib/headway/NPClient64.dll"
install -Dm644 "${CARGO_TARGET_DIR:-bridge/target}/x86_64-pc-windows-msvc/release/headway-provider.exe" "$files/lib/headway/headway-provider.exe"
licenses="$files/share/licenses/$id"
bash packaging/build-inference.sh "$files/lib/headway"
mv "$files/lib/headway/LICENSE-ncnn" "$licenses/"
install -m644 bridge/LinuxTrack-LICENSE.md bridge/README-CREDIT.txt LICENSE ATTRIBUTION.md camera/LICENSE-ttp camera/models/LICENSE-mediapipe "$licenses/"
install -m644 camera/models/LICENSE "$licenses/LICENSE-yunet"
install -m644 "$ort/LICENSE" "$licenses/LICENSE-onnxruntime"
install -m644 "$ort/ThirdPartyNotices.txt" "$licenses/"
install -Dm644 "packaging/$id.desktop" "$files/share/applications/$id.desktop"
install -Dm644 "packaging/$id.svg" "$files/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "packaging/$id.metainfo.xml" "$files/share/metainfo/$id.metainfo.xml"
desktop-file-validate "$files/share/applications/$id.desktop"
ORT_DYLIB_PATH="$files/lib/libonnxruntime.so.1" "$files/bin/headway" --check-runtime

# Assemble a bundle from the staged Linux build without a Flathub manifest.
cat > "$app/metadata" <<EOF
[Application]
name=$id
runtime=$runtime
sdk=org.gnome.Sdk/x86_64/50
EOF
flatpak build-finish --command=headway --socket=wayland --socket=fallback-x11 \
    --share=ipc --share=network --device=dri --device=usb \
    --env=ORT_DYLIB_PATH=/app/lib/libonnxruntime.so.1 "$app"
# The Actions job already runs in an unprivileged container. Its seccomp
# policy prevents spawning a nested bubblewrap for the icon validator.
export_flags=()
if [[ ${GITHUB_ACTIONS:-} == true && -f /.dockerenv ]]; then
    export_flags+=(--disable-sandbox)
fi
flatpak build-export "${export_flags[@]}" "$work/repo" "$app" test
flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" dist/Headway.flatpak "$id" test
(cd dist && sha256sum Headway.flatpak > Headway.flatpak.sha256)
