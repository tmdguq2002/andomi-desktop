# R33 Windows CI 연속 실패 원인 분석

- 날짜: 2026-12-29. 대상: `e21d772`, `b6fe35d`, `5a10970`. 줄 번호는 따로 적지 않으면 `5a10970` 기준이다.
- 방법: 세 실행의 실패 로그, 코드와 git 이력 확인, 로컬 Linux Chromium 재현. 앱과 시험 코드는 고치지 않았다. 수정안은 임시 사본에서만 돌렸다.
- `ui/`, `dev/`는 `spikes/s1s2/` 아래, `studio-init.js`는 `spikes/s1s2/src-tauri/src/docs_helper/` 아래에 있다.

## 결론

실패 위치는 세 곳이지만 원인은 두 가지다. **실패 2와 3은 같은 원인이고, 시간 문제가 아니다.**

|실행|실패|원인|구분|확신도|
|---|---|---|---|---|
|52384316370|`:672` 질문 카드 글|첫 글자 조각만 보이는 동안 검사해야 하는데, 다음 조각이 1.7초 뒤 자동으로 온다. 느리면 검사가 늦는다|시험의 경쟁 상태|높음(약 95%)|
|52394544145|`:778` `0 !== 3`|OS가 "동작 줄이기"이면 체크박스를 켜도 `motionEnabled()`가 false라 `idle`을 보내지 않는다|앱 동작 퇴행 + 시험의 환경 의존|매우 높음(약 97%)|
|52402184019|`:900` `.andomi-idle` 15초 초과|실패 2와 같다. 보내지 않은 신호를 기다렸으므로 제한 시간을 늘려도 실패한다|같음|매우 높음(약 97%)|

남은 불확실성은 하나다. Windows 러너의 `prefers-reduced-motion` 값을 직접 출력한 로그가 없다. 로컬에서 이 값만 바꾸면 같은 줄, 같은 오류가 나오는 것으로 추론했다.

## 실패 2·3: `idle`을 보내지 않는다

1. 시험은 `studio-test.mjs:658`에서 `emulateMediaFeatures([])`를 부른다. 이것은 "모션 켬"이 아니라 **흉내를 풀고 OS 값으로 돌아가는 것**이다. 로컬 Linux는 `no-preference`, 애니메이션 효과가 꺼진 Windows는 `reduce`가 된다.
2. `:885` `toggleMotion(true)`는 체크박스가 켜졌는지만 확인하므로 통과한다.
3. `ui/docpanel.js:763`은 체크박스와 OS 값을 함께 요구한다.
   `motionEnabled = () => writingMotion.checked && !matchMedia("(prefers-reduced-motion: reduce)").matches`
4. `ui/live-editor.js:144`의 `if (s.motion()) await signal(s.front,live+"idle")`가 건너뛰어져 커서가 0개다.

실패 2는 이 0개를 바로 읽었고, 실패 3은 0개가 3개로 바뀌기를 15초 기다렸다. `5a10970`은 원인을 시간으로 보고 대기 방식만 바꿨기 때문에 고쳐지지 않았다.

### 실제 앱에도 영향이 있다

R32(`e245ced`)는 `const motion = animate && writingMotion.checked`로, 사용자가 켜면 OS 설정보다 우선했다. OS 조건은 `b8f158f`(R33)에서 추가됐다. R32 시험은 `reduce`를 흉내 낸 채 체크박스를 켜고 모션을 확인했고, Windows CI(52226639623)도 통과했다.

지금은 Windows 애니메이션 효과를 끈 사용자가 [작성 모션 보기]를 켜도 아무 효과가 없다. 체크 표시는 남고 안내도 사라진다. 문서 작성과 완성은 정상이다.

설계 문서끼리도 어긋난다. `r27-auc-flow.md:309`와 `r29-auc-skill-flow.md:288`은 저장된 사용자 선택이 우선이라고 하고, `r33-live-editor.md:155`는 OS 값이나 [모션] 끔이면 커서가 없다고 한다. 이 보고서는 R27·R29 쪽을 권한다. 켤 수 있는데 듣지 않는 체크박스는 어느 해석으로도 맞지 않기 때문이다.

### 배제한 가설

|가설|판정|근거|
|---|---|---|
|MessageChannel로 `idle`이 가지 않거나 응답이 없다|배제|`signal()`은 1.5초 안에 응답이 없으면 예외를 내고, `begin()`은 `ready`를 false로 만든다. 그러면 `:898` `warmed()`가 먼저 실패한다. 실제로는 통과했다|
|`holdView`/`nextView` 순서 때문에 막힌다|배제|둘은 `resumeDraft()`(`:916`) 뒤에만 쓰인다. 실패는 그 전인 `:900`이다|
|`idle`은 왔지만 커서가 먼저 지워졌다|배제|`clearIdle()`은 `settle`과 `end`에서만 불린다. 둘 다 아직 보내기 전이다|
|러너가 느리다|배제|동작 줄이기 없이 STUDIO_CPU=6으로 통과했고, 부하 없이 동작 줄이기만 켜면 실패한다|

## 실패 1: 1.7초 안에 검사해야 했다

`e21d772`의 시험은 두 번째 조각의 지연을 `after = 1700`으로 두고, 첫 조각 '어떤 문서'만 보이는 동안 글을 비교했다. 그 사이 배경에서 Studio 편집기 두 개와 문서를 여느라 메인 스레드가 바쁘다. 검사가 늦으면 뒤 조각이 붙는다. Windows에서 실제로 읽은 '…② 공문서 ③'은 다섯 번째 조각까지의 글과 정확히 같다. 앱은 조각을 올바르게 이어 붙였다.

`b6fe35d`가 두 번째 조각을 신호(`resumeChat`)가 올 때까지 붙잡도록 고쳤고, 뒤의 두 실행은 이 지점을 통과했다. 추가 수정은 필요 없다.

## 로컬 재현

환경: Linux 4코어, Chromium 1255, `target/r33` 시료. "동작 줄이기"는 Chromium 실행 옵션 `--force-prefers-reduced-motion`으로 켰다.

|코드|조건|결과|
|---|---|---|
|`5a10970`|기본|전체 통과(79초)|
|`5a10970`|**동작 줄이기**|**`:900` 15초 초과. 실패 3과 같음**|
|`b6fe35d`|**동작 줄이기**|**`:778` `0 !== 3`. 실패 2와 같음**|
|`5a10970` + 시험 `:658`만 `no-preference`|STUDIO_CPU=6|live 통과(94초). rest는 돌리지 않음|
|`5a10970` + 시험 `:658`만 `no-preference`|동작 줄이기|live(70초), rest(36초) 통과|
|`5a10970` + 앱 `docpanel.js:763`만 수정|동작 줄이기|시험을 고치지 않아도 live(79초), rest 통과|
|`e21d772`|STUDIO_CPU=6|앞쪽 커서 검사에서 먼저 실패해 `:672`까지 가지 못함|
|`e21d772`|질문 카드 구간만 CPU 6배|통과|
|`e21d772`|질문 카드 구간만 CPU 12배|**3회 중 1회 실패 1과 같은 불일치**. 다른 1회는 앞쪽 U8에서 실패해 셈에서 뺐다|
|`e21d772`|질문 카드 구간만 CPU 20배|**같은 불일치(1회)**|

- STUDIO_CPU=6 행은 `:658`이 다른 사본이지만, Linux의 OS 값이 원래 `no-preference`라 조건은 원본과 같다.
- 로컬에서 읽은 글은 끝의 ' 보고서'까지 붙어 있었다. Windows보다 한 조각 늦게 읽은 것이다.
- 대부분 조건당 1회다. 두세 개를 동시에 돌렸으므로 초는 참고값이다.

## 수정안

### 1. 앱: 사용자 선택을 우선한다

`ui/docpanel.js:763`

```js
// The OS preference sets the default below. An explicit choice wins.
const motionEnabled = () => writingMotion.checked;
```

`:764`가 OS 값으로 기본값을 정하므로, 직접 켜지 않은 사용자의 모션은 계속 꺼져 있다. `r33-live-editor.md:155`와 L11도 "OS 값은 기본값만 정한다"로 맞춘다.

### 2. 시험: OS 값에 기대지 않는다

- `studio-test.mjs:407`, `:575`, `:658`의 `emulateMediaFeatures([])`를 명시적인 값으로 바꾼다.
  `[{name:"prefers-reduced-motion", value:"no-preference"}]`
- `reduce`에서 체크박스를 켜면 `.andomi-idle`이 3개, 끄면 0개인 검사를 추가한다. 이 검사가 있으면 1번의 퇴행을 Linux에서도 잡는다.

시험만 고치면 CI는 통과하지만 앱의 퇴행이 가려진다. 둘 다 고쳐야 한다.

### 3. 푸시 전 로컬 확인

`--force-prefers-reduced-motion`을 붙인 실행을 한 번 추가한다. `CHROME`에 이 옵션을 붙이는 작은 셸 스크립트를 지정하면 되고, 시험 코드를 고칠 필요는 없다.

**주의:** `:900` 뒤의 R33 검사는 아직 Windows에서 한 번도 실행되지 않았다. 이번 수정 뒤에 다른 실패가 새로 나올 수 있으므로 아래 덤프를 같은 커밋에 넣기를 권한다.

## 실패 시 덤프를 artifact로 올리기

아래 시험 변경은 임시 사본에서 실제로 실행했다. 실패 3을 재현하자 스크린샷, 콘솔, 프레임별 DOM과 상태(약 430KB)가 저장됐다. `page-1-frame-0.json`에 다음 값이 있어 원인을 바로 알 수 있었다.

```json
{"reducedMotion": true, "motionChecked": true, "motion": false, "idlePens": 0}
```

### `.github/workflows/windows-build.yml`

워크플로 변경은 실행해 보지 않았다.

```diff
       - name: Studio Chromium isolation and offline editor smoke
         if: matrix.app == 'spike-s1s2'
-        timeout-minutes: 2
+        timeout-minutes: 4
         env:
           ANDOMI_HWPDOC_SAMPLES: ${{ github.workspace }}/build/rhwp-samples
+          STUDIO_DUMP: ${{ github.workspace }}/build/studio-dump
           PUPPETEER: ${{ github.workspace }}/build/rhwp/rhwp-studio/node_modules/puppeteer-core/lib/puppeteer/puppeteer-core.js
         run: |
           $env:CHROME = "$env:ProgramFiles/Google/Chrome/Application/chrome.exe"
           node spikes/s1s2/dev/studio-test.mjs
           if ($LASTEXITCODE) { throw "Studio smoke failed" }
 
+      - uses: actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4.6.2
+        if: failure() && matrix.app == 'spike-s1s2'
+        with:
+          name: ci-studio-dump-${{ env.SHORT_VERSION }}-${{ github.run_attempt }}
+          path: build/studio-dump/*
+          if-no-files-found: ignore
+          retention-days: 7
+
```

- 제한을 4분으로 늘리는 이유: 단계가 시간 초과로 강제 종료되면 `catch`가 돌지 않아 덤프도 없다. 로컬 전체 실행이 79초라 2분은 여유가 작다.
- 덤프에는 시험용 가상 자료만 들어간다. 이 단계에는 API 키나 서명 비밀값을 넘기지 않는다.

받기: `gh run download <run id> -p 'ci-studio-dump*'`

### `dev/studio-test.mjs`

```diff
--- a/spikes/s1s2/dev/studio-test.mjs
+++ b/spikes/s1s2/dev/studio-test.mjs
@@ -1,2 +1,2 @@
-import { existsSync, appendFileSync, readFileSync as read } from "node:fs";
+import { existsSync, appendFileSync, mkdirSync, writeFileSync, readFileSync as read } from "node:fs";
 import { createServer } from "node:http";
@@ -29,3 +29,36 @@
 const external = [],
-  errors = [];
+  errors = [],
+  consoleLog = [];
+async function dump(error) {
+  const dir = process.env.STUDIO_DUMP;
+  if (!dir) return;
+  mkdirSync(dir,{recursive:true});
+  const save = (name,data) => writeFileSync(dir+"/"+name,data);
+  const limit = work => Promise.race([work,new Promise((_,no) => setTimeout(no,5000,Error("dump timeout")))]);
+  save("error.txt",String(error?.stack ?? error));
+  save("console.txt",consoleLog.join("\n"));
+  save("errors.json",JSON.stringify({errors,external},null,2));
+  for (const [i,p] of (await browser.pages()).entries()) {
+    await limit(p.screenshot({path:`${dir}/page-${i}.png`})).catch(e => save(`page-${i}-shot-error.txt`,String(e)));
+    for (const [j,f] of p.frames().entries()) {
+      const state = await limit(f.evaluate(() => {
+        const s = typeof liveSession === "function" ? liveSession() : null;
+        return {
+          url:location.href, hidden:document.hidden, active:document.activeElement?.id,
+          viewport:[innerWidth,innerHeight,devicePixelRatio],
+          reducedMotion:matchMedia("(prefers-reduced-motion: reduce)").matches,
+          motionChecked:document.querySelector("#chat-motion")?.checked,
+          motion:s?.motion?.(),
+          live:s && Object.fromEntries(["id","ready","first","stopped","rendering","resized","latest","after"].map(k => [k,s[k] instanceof Promise ? "pending" : s[k]])),
+          idlePens:document.querySelectorAll(".andomi-idle").length,
+          calls:window.__docStub?.calls.map(c => c.cmd),
+          html:document.documentElement.outerHTML,
+        };
+      })).catch(e => ({url:f.url(),error:String(e)}));
+      const {html,...rest} = state;
+      save(`page-${i}-frame-${j}.json`,JSON.stringify(rest,null,2));
+      if (html) save(`page-${i}-frame-${j}.html`,html);
+    }
+  }
+}
 try {
@@ -40,2 +73,3 @@
   page.on("console", (m) => {
+    consoleLog.push(`${new Date().toISOString()} ${m.type()} ${m.text().slice(0,500)}`);
     if (/^stage=(studio_ready|studio|motion|live_\w+) ms=\d+$/.test(m.text())) console.log(m.text());
@@ -1365,2 +1399,3 @@
 } catch (e) {
+  await dump(e).catch(x => console.log("dump failed",x));
   for (const p of await browser.pages())
```
