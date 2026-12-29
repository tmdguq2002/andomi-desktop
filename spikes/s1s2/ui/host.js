let clearSubscribed = false;
export const invoke = (name, args) => {
  if (!clearSubscribed && name !== "docs_close") return Promise.reject("locked");
  return window.__TAURI__.core.invoke(name, args, { headers: { "x-andomi-host": window.__DOC_HOST__ } });
};
export async function listen(name, fn) {
  const off = await window.__TAURI__.event.listen(name, fn, { target: { kind: "WebviewWindow", label: "docpanel" } });

  if (name === "docs://cleared") clearSubscribed = true;
  return off;
}

export const studio = {
  url: "http://studio.localhost/index.html?chrome=embed&renderer=canvas2d",
  target: "http://studio.localhost",
  sandbox: "allow-scripts allow-same-origin",
  allow: "focus-without-user-activation http://studio.localhost",
};

export const text = {
  motionKey: "writing-motion",
  saved: "저장했어요.",
  autoCheckOnSave: true,
  errors: {
    content_loss: "이 문서에는 안도미가 그대로 저장할 수 없는 요소가 있어 저장하지 않았어요. 원본은 그대로예요.",
    locked: "요청이 거부됐어요. 공문서 도우미를 닫고 말풍선에서 다시 열어 주세요.",
    gpt_storage: "ChatGPT 연결 정보를 읽을 수 없습니다. 설정에서 ChatGPT로 다시 로그인하거나 이 PC의 ChatGPT 연결을 해제하세요.",
    invalid_key: "안도미 설정에서 AI 연결을 확인하세요.",
  },
  consent(destination, recovery) {
    return (recovery ? "ChatGPT 연결 정보를 읽을 수 없습니다. 계속하면 이 PC의 손상된 ChatGPT 연결 파일을 삭제합니다. 다시 로그인하려면 취소하고 설정을 여세요. " : "") +
      "일정과 공문서 대화, AI 작성본, 요청한 문단을 " + destination +
      "에 전송합니다. 동의는 이 전송 대상에 대해서만 저장됩니다.";
  },
};
