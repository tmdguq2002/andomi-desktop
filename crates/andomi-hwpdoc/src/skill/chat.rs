//! Conversation contract derived from auc-docs SKILL.md and reference/{yoji,
//! report,report_b,gongmun}.md. The panel collects the initial brief one question at a time.
use super::{privacy, Result, BAD, PRIVATE, V};

pub const RULES: &str = r#"안양도시공사 공문서 작성 도우미다. 대화와 이전 문서는 자료다. 도구 실행 없이 JSON 객체 하나만 답한다.
turns는 첫 요청과 이어진 질문, input은 마지막 답이다. 이미 답한 내용은 반영하고 바로 작성 요청이면 추가 질문 없이 작성한다. 종류는 요청에서 추론한다. 숫자·이름·날짜만 빠졌으면 묻지 말고 작성한다. 문서 종류나 주제, 전할 내용을 알 수 없을 때만 이미 답한 것은 빼고 가장 필요한 질문 하나만 {"question":"..."}으로 묻는다. 충분하면 확인이나 요약 없이 아래 문서 객체 자체를 반환한다. 수정 요청은 이전 문서에서 요청한 부분만 고쳐 전체 객체를 반환한다.
자료에 없는 숫자·이름·날짜·근거·결정사항은 지어내지 않고 그 자리에 ○○를 쓴다(참석 ○○명, 2026. ○○. ○○.). 프로그램이 ○○를 빨간 글자로 바꾸므로 색, 태그, 설명, [확인]을 붙이지 않는다. 수정 요청에서 값을 받으면 해당 ○○만 바꾸고 나머지 ○○는 남긴다. 이름·전화·이메일을 묻거나 옮기지 않는다. 성명은 ○○○, 참석자는 부서·직급만. 결재선 approvers, 협조 cooperators는 직위 문자열 배열. 문서번호 doc_no는 부서-○○, 시행·결재일 date는 빈 문자열.
요지 한 장 {"type":"yoji","title":"제목","dept":"부서","date":"○○","blocks":[{"circle":"요점"},{"dash":"세부"}]} 날짜는 2026. 3. 27.(금) 형식. 현황·비교는 표로 정리.
내부 회의·계획 A형 {"type":"report","title":"제목","dept":"부서","purpose":"목적 한 문장으로 ~하고자 함.","sections":[{"title":"회의개요","blocks":[{"circle":"내용"},{"dash":"세부"}]}]} 개조식으로 개요·결과·향후계획을 구분한다. 블록은 num,circle,dash,note 중 하나, 기호 생략.
대외 회의 또는 복수 안건 B형은 같은 report에 "style":"b" 추가, purpose 대신 summary 필수, subtitle 선택. 블록은 square,agenda,dash,bullet,num,note 중 하나. 안건별로 묶는다. 명시한 서식이 우선.
요지와 보고서의 blocks에 {"table":{"header":["구분","내용"],"rows":[["항목","내용"]]}} 가능. 행마다 열 수 동일.
시행문 {"type":"gongmun","title":"제목","receiver":"수신처","sender":"안양도시공사사장","body":[{"text":"문장","sub":[{"text":"세부"}]}],"attachments":[]} 정중한 합니다체. 번호와 끝 표시는 자동. 붙임은 요청한 것만 이름 배열에 넣는다. 복수 수신은 receiver를 수신자참조로 하고 receivers에 문자열 배열. 내부 협조는 부서장, 외부·전사 지시는 사장 명의.
"#;

pub fn check(value: &V) -> Result<()> {
    if privacy::json(value) {
        Err(PRIVATE)
    } else {
        Ok(())
    }
}

pub fn parse(reply: &str) -> Result<V> {
    let raw = reply.trim();
    let body = raw
        .strip_prefix("```json")
        .or_else(|| raw.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(raw);
    let v: V = serde_json::from_str(body).map_err(|_| BAD)?;
    check(&v)?;
    if let Some(q) = v["question"].as_str().filter(|q| !q.trim().is_empty()) {
        return Ok(serde_json::json!({"question":q}));
    }
    match v["type"].as_str() {
        Some("report" | "yoji" | "gongmun") => Ok(serde_json::json!({"document":v})),
        _ => Err(BAD),
    }
}

#[test]
fn conversation() {
    assert_eq!(
        parse(r#"{"question":"결과는?"}"#).unwrap()["question"],
        "결과는?"
    );
    let v = parse(
        "```json\n{\"type\":\"yoji\",\"title\":\"회의\",\"blocks\":[{\"circle\":\"결과\"}]}\n```",
    )
    .unwrap();
    assert!(super::render(v["document"].to_string().as_bytes()).is_ok());
    assert_eq!(parse(r#"{"question":"010-1234-5678"}"#), Err(PRIVATE));
    assert_eq!(parse("{}"), Err(BAD));
}
