"use strict";
// Browser-only fake of the docpanel commands (docs/design/rhwp-migration.md §4).
// Lives outside ui/ (frontendDist) so it is never bundled. It is injected by a
// test harness (Playwright add_init_script) before docpanel.js runs, and does
// nothing when a real window.__TAURI__ exists. Control it via window.__docStub.
(() => {
  if (self !== top || window.__TAURI__) return;
  window.__DOC_HOST__="test-host";
  const listeners = {};
  const calls = [];
  const failNext = {};          // cmd -> error code, consumed once
  let delay = 30;
  let sendDelay = 30;
  const stub = {
    calls, failNext,
    report: {fix:0, review:0, unfilled:0, truncated:false, items:[]},
    status: {ai: "saved", rules: "default", file: null},
    rulesWarning: null,
    logoAvailable: true,
    subscriptions: [],
    logoResult: "inserted",
    // What the next file dialog returns: a file name, or null for [취소].
    pickOpen: "2027 안전점검 계획(연습).hwpx",
    pickSave: null,
    setDelay(ms, sendMs) { delay = ms; if (sendMs != null) sendDelay = sendMs; },
    setStatus(partial, emitIt = true) { Object.assign(stub.status, partial); if (emitIt) stub.emit("docs://status", {...stub.status}); },
    emit(name, payload) { for (const fn of listeners[name] || []) fn({event: name, payload}); },
  };
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const keys = (args, allowed, required = allowed) => {
    const got = Object.keys(args || {});
    for (const k of got) if (!allowed.includes(k)) throw "stub_contract:" + k;
    for (const k of required) if (!(k in (args || {}))) throw "stub_contract_missing:" + k;
  };
  // Tiny fake parser: enough to produce each issue type by line number.
  function check(md) {
    if ([...md].length > 20000) throw "too_large";
    const issues = [];
    const stats = {headings: 0, bullets: 0, tables: 0, orgcharts: 0, paragraphs: 0};
    let lastHeading = 1;
    md.replace(/\r\n/g, "\n").split("\n").forEach((line, i) => {
      const n = i + 1;
      if (/[\u0000-\u0008\u000b-\u001f]/.test(line)) issues.push({line: n, severity: "error", code: "control_char"});
      const h = /^(#{1,5}) /.exec(line);
      if (h) {
        if (h[1].length === 1 && i > 0) issues.push({line: n, severity: "error", code: "title_not_first"});
        if (h[1].length > 1) { if (h[1].length > lastHeading + 1) issues.push({line: n, severity: "warning", code: "level_skip"}); lastHeading = h[1].length; stats.headings++; }
      } else if (/^ *[-*] /.test(line)) {
        if ((line.length - line.trimStart().length) % 2) issues.push({line: n, severity: "warning", code: "indent_rounded"});
        stats.bullets++;
      } else if (/^\|/.test(line)) { if (/^\|[-: |]+\|$/.test(line)) stats.tables++; if (line.split("|").length > 12) issues.push({line: n, severity: "error", code: "table_shape"}); }
      else if (line.trim()) stats.paragraphs++;
    });
    return {ok: !issues.some(i => i.severity === "error"), issues, stats};
  }
  const coverGate = c => {
    if (c === null) return;
    const allowed = ["title", "subtitle", "date", "org", "logo"];
    for (const k of Object.keys(c)) if (!allowed.includes(k)) throw "stub_contract:cover." + k;
    if (typeof c.title !== "string" || !c.title || !/^\d{4}-\d\d-\d\d$/.test(c.date) || typeof c.logo !== "boolean") throw "invalid_input";
  };
  const logoOf = c => c && c.logo && stub.logoAvailable ? stub.logoResult : "skipped";
  const handlers = {
    docs_status: a => (keys(a, []), {...stub.status}),

    docs_rules: a => (keys(a, []), {name: "임시 기본값(공사 서식 확인 전)", source: "default", logoAvailable: stub.logoAvailable,
      levels: [["l1", "□", "휴먼명조", 15], ["l2", "○", "휴먼명조", 15], ["l3", "−", "휴먼명조", 15], ["l4", "·", "휴먼명조", 15], ["note", "*", "중고딕", 13], ["ref", "※", "중고딕", 13]]
        .map(([id, symbol, font, size]) => ({id, symbol, font, size})), ...(stub.rulesWarning ? {warning: stub.rulesWarning} : {})}),
    docs_check: a => {
      keys(a, ["data"]);
      if (!a.data || !atob(a.data)) throw "invalid_file";
      return stub.checkReply ? stub.checkReply() : stub.report;
    },
    docs_md_check: a => (keys(a, ["markdown"]), check(a.markdown)),
    docs_create: a => (keys(a,["markdown","form"]),a.form ? stub.auc[a.form.kind] : a.markdown ? stub.sample : stub.blank),
    docs_transform: a => (keys(a,["data","cover"]),coverGate(a.cover),{data:a.data,formatted:1,logo:logoOf(a.cover)}),
    docs_polish_targets: a => (keys(a,["data"]),stub.batch.targets),
    docs_paragraph: a => (keys(a,["data","section","paragraph"]),stub.batch?.facts[a.paragraph-1] ?? stub.facts),
    docs_file_open: a => {
      keys(a,[]);
      if (!stub.pickOpen) throw "cancelled";
      return {name:stub.pickOpen,format:"hwpx",data:stub.sample};
    },
    docs_file_save: a => {
      keys(a,["data","format","saveAs"]);
      if (!a.data) throw "invalid_file";
      stub.saved=(stub.saved||0)+1;
      return {name:stub.pickSave||"문서."+a.format,format:a.format};
    },
    docs_file_close: a => keys(a,["acceptOpen"]),
    docs_ai_consent: ({agreed}) => {
      if (agreed) stub.agreed = true;
      return {agreed:!!stub.agreed, destination:"AI"};
    },
    docs_chat_render: ({document}) => {
      if (document.title === "blocked") throw "auc_privacy";
      return stub.auc[document.style === "b" ? "report_b" : document.type];
    },
    docs_ai_send: async p => {
      if (!stub.agreed) throw "consent_required";
      stub.sent = (stub.sent || 0) + 1;
      await wait(sendDelay);
      if (p.templateId === "chat") {
        const {previous, turns, input} = p.conversation;
        if (!previous && !turns.length) return {question:"결정 사항은 무엇인가요?"};
        return {document:{type:"report",style:"b",title:input,dept:"기획부",summary:"회의",sections:[{title:"결과",blocks:[{square:"추진"}]}]}};
      }
      if (p.templateId==="polish") return {replacement:"시설을 점검합니다."};
      if (p.templateId === "cover-title") return {candidates: ["2027년 시설 안전점검 추진계획", {title: "2027년 공공시설 안전점검 계획", subtitle: "노후 시설 중심"}, "<b>굵은</b> 제목"]};
      throw "invalid_input";
    },
    docs_ai_cancel: a => (keys(a, []), "ok"),
    docs_close: a => (keys(a, []), stub.closed = (stub.closed || 0) + 1, "ok")
  };
  window.__docStub = stub;
  window.__TAURI__ = {
    core: {
      async invoke(cmd, args, options) {
        if(options?.headers?.["x-andomi-host"]!=="test-host") throw "locked";
        calls.push({cmd, args: args === undefined ? undefined : JSON.parse(JSON.stringify(args))});
        await wait(delay);
        if (failNext[cmd]) { const c = failNext[cmd]; delete failNext[cmd]; throw c; }
        if (!handlers[cmd]) throw "stub_unknown_command:" + cmd;
        return handlers[cmd](args);
      }
    },
    event: {
      async listen(name, fn, options) {
        stub.subscriptions.push({name, target: options?.target});
        (listeners[name] ||= []).push(fn);
        return () => { listeners[name] = listeners[name].filter(f => f !== fn); };
      }
    }
  };
  // Optional scenario via query string, e.g. docpanel.html?stub=nokey
  const q = new URLSearchParams(location.search).get("stub");
  if (q === "nokey") stub.status.ai = "none";
  if (q === "no_logo") stub.logoAvailable = false;
})();
