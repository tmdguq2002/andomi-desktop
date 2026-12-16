"""모델 파일 경로. bench.py가 onnx를 불러오지 않도록(RSS 왜곡 방지) 따로 둔다."""
from common import MODELS, OUT, REPO


def target(model, variant):
    if variant == "fp32":
        return REPO / "models/bg" / MODELS[model]["file"]
    return OUT / "models" / f"{model}.{variant}.onnx"
