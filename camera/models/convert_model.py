"""Offline conversion only. Run with the pinned input file as the sole argument.
See ATTRIBUTION.md for source, license and tool versions. Expand float16
constants, transpose NHWC to NCHW and verify both outputs before writing.
"""

import tflite as t, numpy as np
from pathlib import Path
from hashlib import sha256
import sys

src = Path(sys.argv[1]).read_bytes()
if (
    sha256(src).hexdigest()
    != "1055cb9d4a9ca8b8c688902a3a5194311138ba256bcc94e336d8373a5f30c814"
):
    raise ValueError("Expected the pinned MediaPipe face_landmark.tflite")
model = t.Model.GetRootAsModel(src, 0)
g = model.Subgraphs(0)
codes = {v: k for k, v in vars(t.BuiltinOperator).items() if isinstance(v, int)}
ops = [g.Operators(i) for i in range(g.OperatorsLength())]


def kind(op):
    return codes[model.OperatorCodes(op.OpcodeIndex()).BuiltinCode()]


def shape(i):
    return list(map(int, g.Tensors(i).ShapeAsNumpy()))


import onnx as ox
from onnx import helper as h, numpy_helper as nh

nodes = []
init = []
weights = {}


def data(i, dtype):
    return np.frombuffer(
        model.Buffers(g.Tensors(i).Buffer()).DataAsNumpy(), dtype
    ).reshape(shape(i))


for op in ops:
    k = kind(op)
    inp = list(op.InputsAsNumpy())
    out = op.Outputs(0)
    x = inp[0]
    if k == "DEQUANTIZE":
        weights[out] = data(x, np.float16).astype(np.float32)
        continue
    attrs = {}
    if k in ("CONV_2D", "DEPTHWISE_CONV_2D", "MAX_POOL_2D"):
        cfg = {
            "CONV_2D": t.Conv2DOptions,
            "DEPTHWISE_CONV_2D": t.DepthwiseConv2DOptions,
            "MAX_POOL_2D": t.Pool2DOptions,
        }[k]()
        opt = op.BuiltinOptions()
        cfg.Init(opt.Bytes, opt.Pos)
        assert cfg.FusedActivationFunction() == 0
        attrs["strides"] = [cfg.StrideH(), cfg.StrideW()]
        attrs["auto_pad"] = "SAME_UPPER" if cfg.Padding() == 0 else "VALID"
        if k == "MAX_POOL_2D":
            name = "MaxPool"
            attrs["kernel_shape"] = [cfg.FilterHeight(), cfg.FilterWidth()]
        else:
            name = "Conv"
            w = inp[1]
            if k == "DEPTHWISE_CONV_2D":
                attrs["group"] = shape(x)[-1]
                weights[w] = weights[w].transpose(3, 0, 1, 2)
            else:
                weights[w] = weights[w].transpose(0, 3, 1, 2)
    elif k == "ADD":
        name = "Add"
    elif k == "PRELU":
        name = "PRelu"
        weights[inp[1]] = weights[inp[1]].reshape(-1, 1, 1)
    elif k == "PAD":
        name = "Pad"
        weights[inp[1]] = (
            data(inp[1], np.int32)[[0, 3, 1, 2]].T.flatten().astype(np.int64)
        )
    else:
        raise ValueError(k)
    nodes.append(h.make_node(name, list(map(str, inp)), [str(out)], **attrs))


def info(i):
    n, hgt, w, c = shape(i)
    return h.make_tensor_value_info(str(i), ox.TensorProto.FLOAT, [n, c, hgt, w])


graph = h.make_graph(
    nodes,
    "face_landmark",
    [info(0)],
    [info(i) for i in g.OutputsAsNumpy()],
    [nh.from_array(a, str(i)) for i, a in weights.items()],
)
net = h.make_model(graph, opset_imports=[h.make_opsetid("", 17)], ir_version=9)
ox.checker.check_model(net)
payload = net.SerializeToString()
import onnxruntime as rt
from ai_edge_litert.interpreter import Interpreter

ref = Interpreter(model_content=src)
ref.allocate_tensors()
ort = rt.InferenceSession(payload)
for i in range(3):
    arr = np.random.default_rng(i).random((1, 192, 192, 3), dtype=np.float32)
    ref.set_tensor(0, arr)
    ref.invoke()
    for j, v in zip(
        g.OutputsAsNumpy(), ort.run(None, {"0": arr.transpose(0, 3, 1, 2)})
    ):
        err = np.abs(v.flatten() - ref.get_tensor(int(j)).flatten()).max()
        print(j, err)
        if not err < 0.005:
            raise ValueError("Output mismatch")


Path("face_landmark.onnx").write_bytes(payload)
