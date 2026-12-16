"""fp32 원본에서 비교용 변형을 만든다.

사용: python convert.py <모델> <trim|fp16|int8-static|int8-dynamic>
trim은 가중치를 바꾸지 않고 첫 출력만 남긴 fp32다. 나머지 변형은 trim에서 만든다.
"""
import sys
import tempfile
from pathlib import Path

import onnx
import onnx.version_converter
from onnx.utils import Extractor
from onnxruntime.quantization import (CalibrationDataReader, CalibrationMethod, QuantFormat, QuantType,
                                      quantize_dynamic, quantize_static)
from onnxruntime.quantization.shape_inference import quant_pre_process

from common import MODELS, calibration_set, load_rgb, preprocess
from paths import target


def trim(model):
    m = onnx.load(target(model, "fp32"))
    out = Extractor(m).extract_model([m.graph.input[0].name], [m.graph.output[0].name])
    onnx.checker.check_model(out)
    return out


class Reader(CalibrationDataReader):
    def __init__(self, model, name):
        cfg = MODELS[model]
        files = calibration_set()
        print("calibration images:", len(files))
        self.it = ({name: preprocess(load_rgb(p), cfg)} for p in files)

    def get_next(self):
        return next(self.it, None)


def main(model, variant):
    dst = target(model, variant)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if variant == "trim":
        onnx.save(trim(model), dst)
        return
    src = target(model, "trim")
    if variant == "fp16":
        from onnxconverter_common import float16
        m = onnx.shape_inference.infer_shapes(onnx.load(src))
        onnx.save(float16.convert_float_to_float16(m, keep_io_types=True), dst)
        return
    with tempfile.TemporaryDirectory(dir=dst.parent) as tmp:
        pre = Path(tmp) / "pre.onnx"
        m = onnx.load(src)
        if m.opset_import[0].version < 13:  # 채널별 양자화(DequantizeLinear axis)는 opset 13부터
            m = onnx.version_converter.convert_version(m, 13)
        onnx.save(m, Path(tmp) / "src.onnx")
        quant_pre_process(str(Path(tmp) / "src.onnx"), str(pre), skip_symbolic_shape=True)
        if variant == "int8-dynamic":
            quantize_dynamic(pre, dst, weight_type=QuantType.QInt8, per_channel=True)
        elif variant == "int8-static":
            name = onnx.load(pre).graph.input[0].name
            quantize_static(pre, dst, Reader(model, name), quant_format=QuantFormat.QDQ, per_channel=True,
                            activation_type=QuantType.QUInt8, weight_type=QuantType.QInt8, reduce_range=False,
                            op_types_to_quantize=["Conv", "MatMul"], calibrate_method=CalibrationMethod.MinMax)
        else:
            raise SystemExit(f"unknown variant {variant}")


if __name__ == "__main__":
    main(*sys.argv[1:3])
    p = target(*sys.argv[1:3])
    print(p, p.stat().st_size)
