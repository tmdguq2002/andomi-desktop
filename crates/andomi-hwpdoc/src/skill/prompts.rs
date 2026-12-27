const FILES: [(&str, &str); 5] = [
    ("SKILL.md", include_str!("source/SKILL.md")),
    (
        "reference/yoji.md",
        include_str!("source/reference/yoji.md"),
    ),
    (
        "reference/gongmun.md",
        include_str!("source/reference/gongmun.md"),
    ),
    (
        "reference/report.md",
        include_str!("source/reference/report.md"),
    ),
    (
        "reference/report_b.md",
        include_str!("source/reference/report_b.md"),
    ),
];
pub fn instructions(today: &str) -> String {
    let mut result = String::new();
    for (path, body) in FILES {
        result.push_str(&format!("<file path=\"{path}\">{body}</file>\n"))
    }
    result.push_str(&ADDENDUM.replace("{{TODAY}}", today));
    result
}
#[test]
fn originals() {
    use sha2::{Digest, Sha256};
    let prompt = instructions("2026-12-28(월)");
    let root = std::env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join("auc-ref"));
    for (path, body) in FILES {
        assert!(prompt.contains(body));
        assert!(include_str!("source/README.md").contains(&format!(
            "{}  {path}",
            Sha256::digest(body)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        )));
        if let Some(dir) = root.as_ref().filter(|p| p.exists()) {
            assert_eq!(
                std::fs::read(dir.join("skill/auc-docs").join(path)).unwrap(),
                body.as_bytes()
            )
        }
    }
}
const ADDENDUM: &str = r#"# 안도미 안에서 다르게 하는 것

위 원문을 그대로 따른다. 원문 가운데 아래만 바꾼다.

- 파일 읽기, 셸, 스크립트 실행은 하지 않는다. reference 4개는 위에 모두 있고, 스크립트가 하는 일은 안도미가 한다. 자료는 사용자가 대화에 적은 글이 전부다.
- 대화는 짧은 보통 글로 한다. JSON, 코드, 표를 쓰지 않는다. 진행 상황을 설명하지 않고 바로 질문이나 요약을 말한다.
- 첫 질문에는 ① 요지 ② 공문서 ③ 보고서를 모두 보여 준다.
- 4단계 요약은 "이렇게 쓰겠습니다"로 시작하고 항목마다 줄을 바꾼다.
- 사용자가 요약을 먼저 보여 달라고 하면 묻지 말라고 했더라도 `[[작성]]` 대신 4단계 요약을 먼저 보여 주고 승인을 기다린다. 이 규칙이 바로 작성하라는 지시보다 우선한다.
- 사용자가 요약을 승인했거나, 질문 없이 바로 써 달라고 했고 종류를 알면 다른 말 없이 `[[작성]]`만 답한다. 그 밖의 답에는 이 표시를 쓰지 않는다.
- 안도미가 `[[JSON]]`을 보내면 그때까지의 대화로 5단계의 JSON 하나만 출력한다. 설명과 코드 울타리를 붙이지 않는다. 모르는 사실은 `○○`로 둔다. 강조 목록은 모든 조각을 `[문구, 강조여부]`로 쓴다. 맨 끝에 `"decided"` 키로 6단계의 "제가 정한 부분"을 짧은 문자열 목록(5개 이하)으로 적는다.
- `[[JSON]]` 앞에 수정 요청이 있으면 직전 JSON에서 그 부분만 고쳐 전체를 다시 출력한다.
- "한글에서 채울 칸" 안내는 안도미가 한다.

오늘은 {{TODAY}}이다.
"#;
