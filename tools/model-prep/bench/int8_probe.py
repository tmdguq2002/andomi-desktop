"""IS-Net int8-static 품질 붕괴가 설정 탓인지 확인하는 짧은 실험. 8장에서 fp32 마스크와 비교한다.

사용: python int8_probe.py <모델>   (반드시 메모리 상한을 건 cgroup에서 실행)
"""
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
from onnxruntime.quantization import CalibrationMethod, QuantFormat, QuantType, quantize_static
from onnxruntime.quantization.shape_inference import quant_pre_process
from PIL import Image

from common import MODELS, OUT, postprocess, test_set
from convert import Reader
from paths import target

model = sys.argv[1]
cfg = MODELS[model]
ort.set_default_logger_severity(3)
files = [test_set()[i] for i in np.linspace(0, 47, 8).round().astype(int)]
U8, S8 = QuantType.QUInt8, QuantType.QInt8
with tempfile.TemporaryDirectory(dir=OUT / "models") as tmp:
    tmp = Path(tmp)
    m = onnx.load(target(model, "trim"))
    if m.opset_import[0].version < 13:
        m = onnx.version_converter.convert_version(m, 13)
    onnx.save(m, tmp / "src.onnx")
    quant_pre_process(str(tmp / "src.onnx"), str(tmp / "pre.onnx"), skip_symbolic_shape=True)
    g = onnx.load(tmp / "pre.onnx").graph
    convs = [n.name for n in g.node if n.op_type == "Conv"]
    n = len(convs)
    base = dict(activation_type=U8, weight_type=S8, per_channel=True, reduce_range=False)
    trials = {
        "base": base,
        "reduce_range": base | dict(reduce_range=True),
        "S8S8": base | dict(activation_type=S8),
        "U8U8 per-tensor": base | dict(weight_type=U8, per_channel=False),
        "앞 10%·뒤 25% Conv 제외": base | dict(nodes_to_exclude=convs[:n // 10] + convs[-n // 4:]),
        "뒤 50% Conv 제외": base | dict(nodes_to_exclude=convs[n // 2:]),
    }
    for name, kw in trials.items():
        quantize_static(tmp / "pre.onnx", tmp / "q.onnx", Reader(model, g.input[0].name),
                        quant_format=QuantFormat.QDQ, op_types_to_quantize=["Conv"],
                        calibrate_method=CalibrationMethod.MinMax, **kw)
        so = ort.SessionOptions()
        so.enable_cpu_mem_arena = False
        for opt in ("ALL", "DISABLE_ALL"):  # 최적화를 끄면 int8 커널 대신 fp32 모의 연산이 된다
            so.graph_optimization_level = getattr(ort.GraphOptimizationLevel, f"ORT_{'ENABLE_ALL' if opt == 'ALL' else opt}")
            s = ort.InferenceSession(str(tmp / "q.onnx"), so, providers=["CPUExecutionProvider"])
            mae, ts = [], []
            for _, p in files:
                x = np.load(OUT / "inputs" / model / f"{p.stem}.npy")
                t = time.perf_counter()
                y = s.run(None, {g.input[0].name: x})[0]
                ts.append(time.perf_counter() - t)
                ref = np.asarray(Image.open(OUT / "masks" / f"{model}.fp32" / f"{p.stem}.png"), np.float32) / 255
                mae.append(float(abs(postprocess(y, cfg) - ref).mean()))
            print(f"{model} | {name} | opt={opt} | MAE {np.mean(mae):.4f} (max {max(mae):.4f}) | {np.median(ts):.2f}s", flush=True)
