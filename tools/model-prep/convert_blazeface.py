"""BlazeFace TFLite -> ONNX conversion (DS-01b).

Usage (from tools/model-prep, after `uv sync --group convert`):
    uv run python -I convert_blazeface.py <src.tflite> <dst.onnx>

- Converts with tflite2onnx (input becomes NCHW float32).
- Canonicalizes initializer/value_info order so the output is byte-reproducible
  (tflite2onnx emits them in set-iteration order otherwise).
- Runs the TFLite model and the ONNX model on the same seeded random input and
  fails if any output differs by more than ATOL. This is a conversion sanity check,
  not a quality benchmark.
"""

import sys

import numpy as np
import onnx
import onnxruntime as ort
import tflite2onnx
from ai_edge_litert.interpreter import Interpreter

ATOL = 1e-3


def canonicalize(path: str) -> None:
    m = onnx.load(path)
    g = m.graph
    inits = sorted(g.initializer, key=lambda t: t.name)
    del g.initializer[:]
    g.initializer.extend(inits)
    vis = sorted(g.value_info, key=lambda t: t.name)
    del g.value_info[:]
    g.value_info.extend(vis)
    onnx.checker.check_model(m)
    onnx.save(m, path)


def compare(tfl: str, onx: str) -> float:
    it = Interpreter(model_path=tfl)
    it.allocate_tensors()
    ind = it.get_input_details()[0]
    x = np.random.default_rng(0).uniform(-1, 1, ind["shape"]).astype(np.float32)
    it.set_tensor(ind["index"], x)
    it.invoke()
    ref = {o["name"]: it.get_tensor(o["index"]) for o in it.get_output_details()}

    s = ort.InferenceSession(onx, providers=["CPUExecutionProvider"])
    inp = s.get_inputs()[0]
    feed = {inp.name: x.transpose(0, 3, 1, 2).copy() if inp.shape[1] == 3 else x}
    worst = 0.0
    for o, r in zip(s.get_outputs(), s.run(None, feed)):
        if o.name not in ref or ref[o.name].shape != r.shape:
            raise SystemExit(f"output mismatch: {o.name} {r.shape}")
        d = float(np.abs(ref[o.name] - r).max())
        print(f"  {o.name} {tuple(r.shape)} max_abs_diff={d:.3g}")
        worst = max(worst, d)
    return worst


def main() -> None:
    src, dst = sys.argv[1], sys.argv[2]
    tflite2onnx.convert(src, dst)
    canonicalize(dst)
    worst = compare(src, dst)
    if worst > ATOL:
        raise SystemExit(f"FAIL: max_abs_diff {worst} > {ATOL}")
    print(f"OK {dst} (max_abs_diff {worst:.3g} <= {ATOL})")


if __name__ == "__main__":
    main()
