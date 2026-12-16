"""fp32 그리드를 보고 매긴 3점 척도(3 그대로 쓸 만함, 2 손질 필요, 1 쓰기 어려움).

평가자 1명(AI 에이전트), 모델명을 가리지 않은 평가다. 정답 마스크 기반 지표가 아니다.
각 문자열은 common.test_set()의 유형 안 순서와 같다.
"""
from common import test_set

R = {
    #                portrait        hair           object       logo       group
    "isnet":         ("112132213212", "11231132222", "322233121", "3332132", "221223123"),
    "birefnet-lite": ("333333333323", "32233233332", "332333333", "2321121", "333333323"),
    "u2netp":        ("112121212212", "12222122222", "231132121", "1111111", "212222122"),
}
KINDS = ("portrait", "hair", "object", "logo", "group")

if __name__ == "__main__":
    names = [k for k, _ in test_set()]
    print("| 모델 | " + " | ".join(KINDS) + " | 전체 | 3점/2점/1점 장수 |\n|" + "---|" * 8)
    for m, rows in R.items():
        assert [len(r) for r in rows] == [names.count(k) for k in KINDS], m
        s = "".join(rows)
        avg = [sum(map(int, r)) / len(r) for r in (*rows, s)]
        print(f"| {m} | " + " | ".join(f"{a:.2f}" for a in avg) + f" | {s.count('3')}/{s.count('2')}/{s.count('1')} |")
