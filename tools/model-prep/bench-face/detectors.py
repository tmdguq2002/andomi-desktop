"""얼굴 검출기 3종의 전처리와 디코딩, 타일 추론, NMS. 앱(Rust) 구현 때 그대로 옮길 수 있게 numpy만 쓴다."""
import numpy as np
import onnxruntime as ort
from PIL import Image

from common import FACE

MODELS = {
    "ultraface": "version-RFB-640.onnx",
    "yunet-2023mar": "face_detection_yunet_2023mar.onnx",
    "yunet-2026may": "face_detection_yunet_2026may.onnx",
    "blaze-short": "blaze_face_short_range.onnx",
    "blaze-full": "blaze_face_full_range.onnx",
}


def blaze_anchors(size, layers):
    """(stride, 격자점당 앵커 수) 목록에서 앵커 중심(0~1)을 만든다. 앵커 크기는 1로 고정."""
    out = []
    for stride, n in layers:
        g = size // stride
        c = (np.arange(g) + 0.5) / g
        yy, xx = np.meshgrid(c, c, indexing="ij")
        out.append(np.repeat(np.stack([xx.ravel(), yy.ravel()], 1), n, 0))
    return np.concatenate(out).astype(np.float32)


class Detector:
    def __init__(self, name, threads=2):
        so = ort.SessionOptions()
        so.intra_op_num_threads = threads
        so.enable_cpu_mem_arena = False
        so.log_severity_level = 3
        self.name = name
        self.s = ort.InferenceSession(str(FACE / MODELS[name]), so, providers=["CPUExecutionProvider"])
        self.yunet = name.startswith("yunet")
        if self.yunet or name == "ultraface":
            self.size = 640
        else:
            self.size = 128 if name == "blaze-short" else 192
            self.anchors = blaze_anchors(self.size, [(8, 2), (16, 6)] if name == "blaze-short" else [(4, 1)])

    def raw(self, im, size=None):
        """한 장을 비율을 지켜 긴 변 size에 맞추고 추론한다. 반환: 상자(입력 좌표계), 점수, 특징점."""
        size = size or self.size
        if self.name == "ultraface":
            if size != 640:
                raise ValueError("UltraFace RFB-640 is fixed at 640 × 480")
            rgb = np.asarray(im.resize((640, 480), Image.BILINEAR), np.float32)
            x = ((rgb - 127) / 128).transpose(2, 0, 1)[None]
            scores, boxes = self.s.run(["scores", "boxes"], {"input": x})
            return boxes[0] * np.array(im.size * 2), scores[0, :, 1], None
        s = size / max(im.size)
        w, h = max(1, round(im.width * s)), max(1, round(im.height * s))
        a = np.asarray(im.resize((w, h), Image.BILINEAR, reducing_gap=2.0), np.float32)
        if self.yunet:  # BGR 0~255, 정규화 없음. 남는 곳은 0으로 채운다.
            W, H = (size, size) if self.name == "yunet-2023mar" else (-(-w // 32) * 32, -(-h // 32) * 32)
            x = np.zeros((H, W, 3), np.float32)
            x[:h, :w] = a[..., ::-1]
            o = dict(zip([o.name for o in self.s.get_outputs()], self.s.run(None, {"input": x.transpose(2, 0, 1)[None]})))
            B, S, K = [], [], []
            for st in (8, 16, 32):
                yy, xx = np.mgrid[:H // st, :W // st]
                g = np.stack([xx.ravel(), yy.ravel()], 1)
                b = o[f"bbox_{st}"][0]
                c, wh = (b[:, :2] + g) * st, np.exp(b[:, 2:]) * st
                B.append(np.concatenate([c - wh / 2, c + wh / 2], 1))
                S.append(np.sqrt(np.clip(o[f"cls_{st}"][0, :, 0], 0, 1) * np.clip(o[f"obj_{st}"][0, :, 0], 0, 1)))
                K.append((o[f"kps_{st}"][0].reshape(-1, 5, 2) + g[:, None]) * st)
            off = np.zeros(2, np.float32)
        else:  # RGB -1~1, 가운데 정렬 정사각 패딩(MediaPipe와 같음)
            x = np.full((size, size, 3), -1, np.float32)
            off = np.array([(size - w) // 2, (size - h) // 2], np.float32)
            x[int(off[1]):int(off[1]) + h, int(off[0]):int(off[0]) + w] = a / 127.5 - 1
            r, c = self.s.run(None, {"input": x.transpose(2, 0, 1)[None]})
            p = r[0].reshape(-1, 8, 2) / size
            ctr, wh = p[:, 0] + self.anchors, p[:, 1]
            B = [np.concatenate([ctr - wh / 2, ctr + wh / 2], 1) * size]
            S = [1 / (1 + np.exp(-np.clip(c[0, :, 0], -80, 80)))]
            K = [(p[:, 2:] + self.anchors[:, None]) * size]
        B, S, K = np.concatenate(B), np.concatenate(S), np.concatenate(K)
        return (B - np.tile(off, 2)) / s, S, (K - off) / s

    def detect(self, im, size=None, grid=0, overlap=0.2, floor=0.05, nms_iou=0.3):
        """grid=0은 전체 1회. grid=n은 전체 1회 + n x n 겹침 타일. 반환: [x0 y0 x1 y1 score]."""
        regions = [(0, 0, *im.size)]
        if grid:
            tw, th = (L / (grid - (grid - 1) * overlap) for L in im.size)
            regions += [tuple(round(v) for v in (c * tw * (1 - overlap), r * th * (1 - overlap),
                                                 c * tw * (1 - overlap) + tw, r * th * (1 - overlap) + th))
                        for r in range(grid) for c in range(grid)]
        D = []
        for i, (x0, y0, x1, y1) in enumerate(regions):
            b, s, _ = self.raw(im if i == 0 else im.crop((x0, y0, x1, y1)), size)
            k = s >= floor
            b = b[k] + np.array([x0, y0, x0, y0])
            b = np.clip(b, 0, [im.width, im.height] * 2)
            D.append(np.concatenate([b, s[k, None]], 1))
        return nms(np.concatenate(D), nms_iou)


def iou_matrix(a, b):
    lt, rb = np.maximum(a[:, None, :2], b[None, :, :2]), np.minimum(a[:, None, 2:4], b[None, :, 2:4])
    inter = np.prod(np.clip(rb - lt, 0, None), 2)
    A, B = np.prod(a[:, 2:4] - a[:, :2], 1), np.prod(b[:, 2:4] - b[:, :2], 1)
    return inter / np.maximum(A[:, None] + B[None] - inter, 1e-9), inter / np.maximum(np.minimum(A[:, None], B[None]), 1e-9)


def nms(d, iou=0.3, iom=0.7):
    """IoU 또는 작은 상자 기준 겹침(IoM)이 크면 합친다. IoM은 타일 경계에서 잘린 얼굴의 중복을 없앤다."""
    d = d[np.argsort(-d[:, 4], kind="stable")]
    keep = []
    while len(d):
        keep.append(d[0])
        i, m = iou_matrix(d[:1], d[1:])
        d = d[1:][(i[0] < iou) & (m[0] < iom)]
    return np.array(keep).reshape(-1, 5)
