// Run with Node 22+. Never print the response, exceptions or credentials.
import {open} from "node:fs/promises";
import {constants} from "node:fs";
import {homedir} from "node:os";

async function test() {
  const file = await open(homedir() + "/.config/andomi-test/exaone.key", constants.O_RDONLY | constants.O_NOFOLLOW);
  let key;
  try {
    const stat = await file.stat();
    if (!stat.isFile() || stat.uid !== process.getuid() || (stat.mode & 0o777) !== 0o600 || stat.size > 1026) throw Error();
    key = (await file.readFile("utf8")).trim();
    if (!/^[!-~]{1,1024}$/.test(key) || key === "PENDING_USER_INPUT") throw Error();
  } finally { await file.close(); }
  for (const max_tokens of [16, 2048]) {
    const response = await fetch("https://api.exaone.ai/v1/chat/completions", {
      method:"POST", redirect:"error", signal:AbortSignal.timeout(25000),
      headers:{"Content-Type":"application/json", Authorization:"Bearer " + key},
      body:JSON.stringify({model:"k-exaone", stream:false, reasoning_effort:"low", max_tokens,
        messages:[{role:"user", content:"연결 확인용입니다. 안녕하세요 라고만 답하세요."}]})
    });
    console.log(max_tokens === 16 ? "키 확인" : "짧은 대화", response.status);
    if (response.status !== 200) throw Error();
    const data = await response.json();
    if (!data || typeof data !== "object" || Array.isArray(data) || data.error != null) throw Error();
    if (max_tokens === 16) continue;
    const choice = data.choices[0], msg = choice.message;
    console.log({exactModel:data.model === "k-exaone", length:choice.finish_reason === "length",
      content:!!msg.content?.trim(), reasoning:!!msg.reasoning_content?.trim()});
    if (!/^k-exaone(?:[-.:].+)?$/.test(data.model) || data.choices.length !== 1 ||
        !["stop","length"].includes(choice.finish_reason) || msg.role !== "assistant" ||
        msg.tool_calls?.length || msg.function_call || !(msg.content?.trim() || msg.reasoning_content?.trim())) throw Error();
  }
}
test().catch(e => {
  console.error(e.code === "ENOENT" ? "실키 미확인" : "시험 실패 · 키 파일 권한(600), 연결 및 응답 확인 필요");
  process.exitCode = 1;
});
