"""Packs the Heart voice from the Paradee ONNX model into data/voice.bin.

    python tools/voice.py paradee_int8.onnx data/voice.bin

Weights stay 8-bit. Everything that depends only on the chosen voice (style vectors and the
layers that turn them into scales and shifts) is worked out here, once, so the app never does.

File: "VOX1", u32 count, then per tensor: u8 name length, name, u8 kind (0 f32, 1 i8 with one
scale per row, 2 i8 with one scale per column), u8 dimensions, u32 each, scales (f32), values.
"""
import struct
import sys

import numpy as np
import onnx
from onnx import numpy_helper

graph = onnx.load(sys.argv[1]).graph
const = {t.name: numpy_helper.to_array(t) for t in graph.initializer}
const |= {n.output[0]: numpy_helper.to_array(n.attribute[0].t) for n in graph.node
          if n.op_type == "Constant" and n.attribute[0].name == "value"}
made_by = {out: node for node in graph.node for out in node.output}
users = {}
for node in graph.node:
    for name in node.input:
        users.setdefault(name, []).append(node)
HEART = 0
out = {}


def quantised(name):
    """(int8 values, scale, axis) for a weight, looking through the file's cast nodes."""
    node = made_by.get(name)
    if node is not None and node.op_type == "Identity":
        return quantised(node.input[0])
    assert node is not None and node.op_type == "DequantizeLinear", (name, node and node.op_type)
    axis = next((a.i for a in node.attribute if a.name == "axis"), 1)
    values, scale = const[node.input[0]], floats(node.input[1])
    assert values.dtype == np.int8 and not np.any(const.get(node.input[2], 0))
    return values, np.atleast_1d(scale), axis % values.ndim


def floats(name):
    if name in const:
        return const[name].astype(np.float32)
    node = made_by[name]
    if node.op_type == "DequantizeLinear":
        values, scale, axis = quantised(name)
        shape = [1] * values.ndim
        shape[axis] = -1
        return values * scale.reshape(shape)
    assert node.op_type in ("Cast", "Identity"), (name, node.op_type)
    return floats(node.input[0])


def matrix(short, name, order, shape=None):
    """Stores an 8-bit weight with its axes reordered, keeping the scale axis first or last."""
    values, scale, axis = quantised(name)
    axis = order.index(axis)
    values = values.transpose(order)
    if shape:
        values = values.reshape(shape)
    if len(scale) == 1:
        scale, axis = np.repeat(scale, values.shape[0]), 0
    assert axis in (0, len(order) - 1), (short, axis)
    out[short] = (1 if axis == 0 else 2, values, scale)


def vector(short, value):
    out[short] = (0, np.asarray(value, np.float32), None)


def linear(short, bias):
    """The matrix product in front of a named bias."""
    add = next(n for n in users[bias] if n.op_type == "Add") if bias in users else None
    if add is None:
        cast = next(o for o, n in made_by.items() if n.op_type == "Cast" and n.input[0] == bias + "_16")
        add = next(n for n in users[cast] if n.op_type == "Add")
    product = next(made_by[i] for i in add.input if i in made_by and made_by[i].op_type == "MatMul")
    matrix(short, product.input[1], [0, 1])
    vector(short + ".b", floats(bias))


def conv(short, name, bias=True):
    matrix(short, name + ".weight", [2, 1, 0])
    if bias:
        vector(short + ".b", floats(name + ".bias"))


def style(name, table):
    fc, half = name + ".fc", None
    gain = floats(fc + ".weight") @ floats(table)[HEART] + floats(fc + ".bias")
    half = len(gain) // 2
    return 1 + gain[:half], gain[half:]


def styled_norm(short, name, table):
    scale, shift = style(name, table)
    vector(short + ".s", scale * floats(name + ".norm.weight"))
    vector(short + ".t", scale * floats(name + ".norm.bias") + shift)


def lstm(short, node):
    """Input weights as input × gates, recurrent weights as gates × state, for each direction."""
    for i, part in ((1, "w"), (2, "r")):
        values, scale, axis = quantised(node.input[i])
        assert axis < 2, (short, axis)
        for d, way in enumerate("fb"):
            gate = scale if axis == 1 else np.repeat(scale[d], values.shape[1])
            out[f"{short}.{part}{way}"] = (2, values[d].T, gate) if part == "w" else (1, values[d], gate)
    bias = floats(node.input[3])
    half = bias.shape[1] // 2
    for d, way in enumerate("fb"):
        vector(f"{short}.b{way}", bias[d, :half] + bias[d, half:])


def residual(short, name, table, shortcut, pool=False):
    styled_norm(short + ".n1", name + ".norm1", table)
    styled_norm(short + ".n2", name + ".norm2", table)
    conv(short + ".c1", name + ".conv1")
    conv(short + ".c2", name + ".conv2")
    if shortcut:
        conv(short + ".skip", name + ".conv1x1", bias=False)
    if pool:
        vector(short + ".pool", floats(name + ".pool.weight")[:, 0].T)
        vector(short + ".pool.b", floats(name + ".pool.bias"))


def bands(short, size):
    """Neighbouring bands blend linearly, so one position per frequency says it all."""
    table = next(v for v in map(floats_or_none, const) if v is not None and v.shape == size)
    vector(short, (table * np.arange(size[0])[:, None]).sum(0))


def floats_or_none(name):
    return const[name].astype(np.float32) if const[name].ndim == 2 and const[name].dtype != np.int8 else None


def scalar_conv(short, name):
    node = next(n for n in graph.node if n.op_type == "Conv" and n.name.startswith("/" + name + "/"))
    vector(short, np.append(floats(node.input[1]).ravel(), floats(node.input[2]).ravel()))


TS, VD = "ts.style", "vd.style"
bert, layer = "ts.bert.", "ts.bert.encoder.albert_layer_groups.0.albert_layers.0."
matrix("word", bert + "embeddings.word_embeddings.weight", [0, 1])
matrix("place", bert + "embeddings.position_embeddings.weight", [0, 1])
vector("type", floats(bert + "embeddings.token_type_embeddings.weight")[0])
linear("widen", bert + "encoder.embedding_hidden_mapping_in.bias")
for short, name in (("q", "attention.query"), ("k", "attention.key"), ("v", "attention.value"),
                    ("o", "attention.dense"), ("ff1", "ffn"), ("ff2", "ffn_output")):
    linear(short, layer + name + ".bias")
for short, name in (("ln0", bert + "embeddings.LayerNorm"), ("ln1", layer + "attention.LayerNorm"),
                    ("ln2", layer + "full_layer_layer_norm")):
    vector(short + ".s", floats(name + ".weight"))
    vector(short + ".t", floats(name + ".bias"))
linear("narrow", "ts.bert_encoder.bias")
vector("style", floats(TS)[HEART])
nodes = [n for n in graph.node if n.op_type == "LSTM"]
for node in nodes:
    key = node.name.strip("/").split("/")[0]
    lstm({"lstms.0": "d0", "lstms.2": "d1", "lstms.4": "d2", "lstm": "len", "lstm_1": "txt", "shared": "tune"}[key], node)
for i in range(3):
    scale, shift = style(f"ts.predictor.text_encoder.lstms.{2 * i + 1}", TS)
    vector(f"d{i}.s", scale)
    vector(f"d{i}.t", shift)
    conv(f"t{i}", f"ts.text_encoder.cnn.{i}.0")
    vector(f"t{i}.s", floats(f"ts.text_encoder.cnn.{i}.1.gamma"))
    vector(f"t{i}.t", floats(f"ts.text_encoder.cnn.{i}.1.beta"))
linear("length", "ts.predictor.duration_proj.linear_layer.bias")
matrix("letter", "ts.text_encoder.embedding.weight", [0, 1])
linear("asr1", "ts.asr_proj.0.bias")
linear("asr2", "ts.asr_proj.2.bias")
conv("res", "vd.asr_res.0")
for short, name in (("f", "F0"), ("n", "N")):
    for i in range(3):
        residual(f"{short}{i}", f"ts.predictor.{name}.{i}", TS, i == 1, i == 1)
    scalar_conv(f"{short}.out", f"{name}_proj")
    scalar_conv(f"{short}.half", f"{name}_conv")
residual("enc", "vd.encode", VD, True)
for i in range(4):
    residual(f"dec{i}", f"vd.decode.{i}", VD, True, i == 3)
conv("in", "vd.head.inp")
for i in range(4):
    name = f"vd.head.blocks.{i}"
    values, scale, axis = quantised(name + ".dw.weight")
    vector(f"h{i}.dw", (values * scale.reshape(-1, 1, 1))[:, 0].T)
    vector(f"h{i}.dw.b", floats(name + ".dw.bias"))
    vector(f"h{i}.s", floats(name + ".norm.weight"))
    vector(f"h{i}.t", floats(name + ".norm.bias"))
    linear(f"h{i}.up", name + ".pw1.bias")
    linear(f"h{i}.down", name + ".pw2.bias")
    vector(f"h{i}.g", floats(name + ".gamma"))
for i in (0, 1):
    vector(f"hn{i}.s", floats(f"vd.head.norm{i}.weight"))
    vector(f"hn{i}.t", floats(f"vd.head.norm{i}.bias"))
linear("wide", "vd.head.out.bias")
linear("fine", "vd.head.out_b.bias")
bands("wide.at", (80, 301))
bands("fine.at", (24, 76))

with open(sys.argv[2], "wb") as file:
    file.write(b"VOX1" + struct.pack("<I", len(out)))
    for name, (kind, values, scale) in out.items():
        file.write(struct.pack("<B", len(name)) + name.encode())
        file.write(struct.pack("<BB", kind, values.ndim) + struct.pack(f"<{values.ndim}I", *values.shape))
        if kind:
            assert len(scale) == values.shape[0 if kind == 1 else -1], (name, values.shape, scale.shape)
            file.write(scale.astype("<f4").tobytes())
        file.write(np.ascontiguousarray(values).tobytes())
print(len(out), "tensors")
