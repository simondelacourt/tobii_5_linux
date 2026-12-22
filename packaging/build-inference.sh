#!/usr/bin/env bash
# Build the isolated Vulkan worker. Run from the repository root.
set -euo pipefail
out=${1:?output directory required}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fetch() {
    curl -fsSL --retry 3 "$1" -o "$work/$2"
    echo "$3  $work/$2" | sha256sum -c -
}
release=20261020
runtime=ncnn-$release-ubuntu-2204-shared
fetch "https://github.com/Tencent/ncnn/releases/download/$release/$runtime.zip" ncnn.zip d3152bf1bc0003b41f7cc8f50636df4fa28c87e63afaa21122e5f4bf759f50ca
fetch "https://raw.githubusercontent.com/Tencent/ncnn/$release/LICENSE.txt" LICENSE-ncnn 7c974bac98848df46be1af5bdaa3c3c9c01f6082a90f55caeb7f60c6208aa255
fetch "https://files.pythonhosted.org/packages/5c/b7/9665ea73f6503fea4f30abbd3eebcea1c8500095496167761a15482354bc/pnnx-20261020-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl" pnnx.zip d50d921e5897293d616444191c1a2dc5366423c81bdb4bd22a985fe8071cf17c
unzip -q "$work/ncnn.zip" -d "$work"
unzip -q "$work/pnnx.zip" pnnx/pnnx -d "$work"
chmod +x "$work/pnnx/pnnx"
mkdir -p "$out"
install -m755 "$work/$runtime/lib/libncnn.so.1.0.$release" "$out/libncnn.so.1"
install -m644 "$work/LICENSE-ncnn" "$out/"
"${CXX:-g++}" -std=c++17 -O2 -I"$work/$runtime/include/ncnn" camera/ncnn.cpp \
    -L"$work/$runtime/lib" -lncnn -ldl -Wl,--dynamic-linker=/lib64/ld-linux-x86-64.so.2 -Wl,-rpath,'$ORIGIN' -o "$out/headway-ncnn"
cp camera/models/face_landmark.onnx "$work/mesh.onnx"
(cd "$work"; pnnx/pnnx mesh.onnx 'inputshape=[1,3,192,192]' fp16=0)
# pnnx leaves the three zero-filled channel extensions as ONNX Pad nodes.
sed -i '/^Pad /{s/^Pad /Padding /;s/20$/20 7=0 8=16/;s/40$/40 7=0 8=32/;s/60$/60 7=0 8=64/;}' "$work/mesh.ncnn.param"
echo "a2fb6135076bbdc632c5d7af1b63714068b40542911342622329fcc95c74d21c  $work/mesh.ncnn.param" | sha256sum -c -
install -m644 "$work"/mesh.ncnn.* "$out/"
# Optional local experiments only. The release workflow supplies no extra weights.
if [[ -n ${HEADWAY_WHENET:-} ]]; then
    echo "28345f49bd38a3e74f5d6b028469fe27b6bf5b09405ffdfa0be4b28db6c2be0e  $HEADWAY_WHENET" | sha256sum -c -
    cp "$HEADWAY_WHENET" "$work/when.onnx"
    (cd "$work"; pnnx/pnnx when.onnx 'inputshape=[1,3,224,224]' fp16=0)
    install -m644 "$work"/when.ncnn.* "$out/"
fi
