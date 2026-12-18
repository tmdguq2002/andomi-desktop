"use strict";
// Browser-only fake of the OFC-03 core for docpanel.html (docs/docs-helper.md §8).
// Lives outside ui/ (frontendDist) so it is never bundled. It is injected by a
// test harness (Playwright add_init_script) before docpanel.js runs, and does
// nothing when a real window.__TAURI__ exists. Control it via window.__docStub.
(() => {
  if (window.__TAURI__) return;
  const listeners = {};
  const calls = [];
  const failNext = {};          // cmd -> error code, consumed once
  const previews = new Map();   // previewId -> {message, expiresAt, templateId}
  let records = [];
  let delay = 30;
  let sendDelay = 30;
  const stub = {
    calls, failNext,
    status: {hwp: "connected", version: "12.0", securityModule: "absent", mode: "compact", ai: "session", rules: "default"},
    rulesWarning: null,
    logoAvailable: true,
    subscriptions: [],
    expiresInSec: 120,
    response: "# 시설 안전점검 추진계획\n\n## 추진 배경\n- 노후 시설 증가\n  - 준공 20년 이상 12개소\n",
    importText: "## 추진 내용\n- 체육시설 점검\n  - 7개소",
    revertExact: true,
    logoResult: "inserted",
    setDelay(ms, sendMs) { delay = ms; if (sendMs != null) sendDelay = sendMs; },
    setStatus(partial, emitIt = true) { Object.assign(stub.status, partial); if (emitIt) stub.emit("docs://status", {...stub.status}); },
    emit(name, payload) { for (const fn of listeners[name] || []) fn({event: name, payload}); },
    clearRecords() { records = []; },
    previewCount: () => previews.size
  };
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const keys = (args, allowed, required = allowed) => {
    const got = Object.keys(args || {});
    for (const k of got) if (!allowed.includes(k)) throw "stub_contract:" + k;
    for (const k of required) if (!(k in (args || {}))) throw "stub_contract_missing:" + k;
  };
  const hwpGate = () => {
    const h = stub.status.hwp;
    if (h === "not_installed") throw "hwp_not_installed";
    if (h === "not_running") throw "hwp_not_running";
    if (h === "busy") throw "hwp_busy";
  };
  const editGate = () => { hwpGate(); if (stub.status.hwp === "readonly") throw "hwp_readonly"; };
  const templates = [
    {id: "plan", title: "추진계획", fields: [
      {id: "subject", label: "사업명", kind: "line", required: true, max: 100},
      {id: "background", label: "추진 배경", kind: "text", required: true, max: 1000},
      {id: "content", label: "주요 내용", kind: "text", required: true, max: 2000},
      {id: "schedule", label: "추진 일정", kind: "text", required: false, max: 500},
      {id: "budget", label: "소요 예산", kind: "line", required: false, max: 200}]},
    {id: "result", title: "결과보고", fields: [
      {id: "subject", label: "사업명", kind: "line", required: true, max: 100},
      {id: "overview", label: "추진 개요", kind: "text", required: true, max: 1000},
      {id: "results", label: "추진 결과", kind: "text", required: true, max: 2000},
      {id: "issues", label: "문제점·개선", kind: "text", required: false, max: 1000},
      {id: "next", label: "향후 계획", kind: "text", required: false, max: 500}]},
    {id: "cover-title", title: "표지 제목 다듬기", fields: [{id: "title", label: "제목", kind: "line", required: true, max: 100}]}
  ];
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
  const handlers = {
    docs_status: a => (keys(a, []), {...stub.status}),
    docs_reconnect: a => {
      keys(a, []);
      if (stub.status.hwp === "not_installed") throw "hwp_not_installed";
      if (stub.reconnectTo) stub.status.hwp = stub.reconnectTo;
      if (stub.status.hwp === "not_running") throw "hwp_not_running";
      return {...stub.status};
    },
    docs_layout: a => {
      keys(a, ["mode", "drag"], ["mode"]);
      if ("drag" in a && (a.drag !== true || a.mode !== stub.status.mode)) throw "invalid_input";
      if (!["compact", "expanded"].includes(a.mode)) throw "invalid_input";
      stub.status.mode = a.mode;
      return {side: "right"};
    },
    docs_rules: a => (keys(a, []), {name: "임시 기본값(공사 서식 확인 전)", source: "default", logoAvailable: stub.logoAvailable,
      levels: [["l1", "□", "휴먼명조", 15], ["l2", "○", "휴먼명조", 15], ["l3", "−", "휴먼명조", 15], ["l4", "·", "휴먼명조", 15], ["note", "*", "중고딕", 13], ["ref", "※", "중고딕", 13]]
        .map(([id, symbol, font, size]) => ({id, symbol, font, size})), ...(stub.rulesWarning ? {warning: stub.rulesWarning} : {})}),
    docs_bullet: a => {
      keys(a, ["level"]);
      if (!["l1", "l2", "l3", "l4", "note", "ref", "none"].includes(a.level)) throw "invalid_input";
      editGate();
      return {paragraphs: 3};
    },
    docs_cover: a => {
      keys(a, ["title", "subtitle", "date", "org", "logo", "confirmed"], ["title", "date", "logo"]);
      if (stub.duplicateTitle && a.confirmed !== true) throw "duplicate_title";
      if (typeof a.title !== "string" || !a.title || !/^\d{4}-\d\d-\d\d$/.test(a.date) || typeof a.logo !== "boolean") throw "invalid_input";
      editGate();
      return {logo: a.logo ? stub.logoResult : "skipped"};
    },
    docs_md_check: a => (keys(a, ["markdown"]), check(a.markdown)),
    docs_md_import: a => (keys(a, []), hwpGate(), {markdown: stub.importText}),
    docs_md_apply: a => {
      keys(a, ["markdown", "target"]);
      if (!["cursor", "selection"].includes(a.target)) throw "invalid_input";
      if (!check(a.markdown).ok) throw "invalid_markdown";
      editGate();
      records.push(a.markdown);
      return {recordId: "rec-" + records.length, paragraphs: 5, tables: 1};
    },
    docs_md_revert: a => {
      keys(a, ["write"]);
      if (typeof a.write !== "boolean") throw "invalid_input";
      a.write ? editGate() : hwpGate();
      if (!records.length || (a.write && !stub.revertExact)) throw "revert_unavailable";
      const md = records[records.length - 1];
      return stub.revertExact ? {markdown: md, exact: true, warnings: []} : {markdown: md, exact: false, warnings: ["bold_lost", "orgchart_table"]};
    },
    docs_templates: a => (keys(a, []), JSON.parse(JSON.stringify(templates))),
    docs_ai_preview: a => {
      keys(a, ["templateId", "fields", "includeSelection"]);
      if (stub.status.ai !== "session") throw "invalid_key";
      const t = templates.find(x => x.id === a.templateId);
      if (!t || typeof a.fields !== "object" || typeof a.includeSelection !== "boolean") throw "invalid_input";
      for (const f of t.fields) if (f.required && !String(a.fields[f.id] || "").trim()) throw "invalid_input";
      if (a.includeSelection) hwpGate();
      let message = t.id === "cover-title"
        ? "다음 보고서 제목을 공문서 표지 제목 3개와 부제 후보로 다듬어 주세요.\n\n제목: " + a.fields.title
        : "다음 내용으로 공공기관 '" + t.title + "' 보고서 초안을 작성하세요.\n\n" + t.fields.map(f => f.label + ": " + (a.fields[f.id] || "없음")).join("\n");
      if (a.includeSelection) message += "\n\n참고 자료:\n" + stub.importText;
      if ([...message].length > 6000) throw "too_large";
      const previewId = "pv-" + Math.random().toString(16).slice(2);
      previews.set(previewId, {message, templateId: t.id, expiresAt: Date.now() + stub.expiresInSec * 1000});
      return {previewId, message, chars: [...message].length, limit: 6000, destination: "api.exaone.ai · k-exaone (LG AI연구원)", includesSelection: a.includeSelection, expiresInSec: stub.expiresInSec};
    },
    docs_ai_send: async a => {
      keys(a, ["previewId", "confirmed"]);
      const p = previews.get(a.previewId);
      previews.delete(a.previewId);
      if (!p || p.expiresAt < Date.now()) throw "preview_expired";
      if (a.confirmed !== true) throw "cancelled";
      stub.sent = (stub.sent || 0) + 1;
      stub.lastSent = p.message;
      await wait(sendDelay);
      if (p.templateId === "cover-title") return {candidates: ["2027년 시설 안전점검 추진계획", {title: "2027년 공공시설 안전점검 계획", subtitle: "노후 시설 중심"}, "<b>굵은</b> 제목"]};
      return {markdown: stub.response, check: check(stub.response)};
    },
    docs_ai_cancel: a => (keys(a, []), previews.clear(), "ok"),
    docs_close: a => (keys(a, []), stub.closed = (stub.closed || 0) + 1, "ok")
  };
  window.__docStub = stub;
  window.__TAURI__ = {
    core: {
      async invoke(cmd, args) {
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
  // Optional scenario via query string, e.g. docpanel.html?stub=not_installed
  const q = new URLSearchParams(location.search).get("stub");
  if (q === "not_installed" || q === "not_running" || q === "busy" || q === "readonly") stub.status.hwp = q;
  if (q === "nokey") stub.status.ai = "none";
  if (q === "expanded") stub.status.mode = "expanded";
  if (q === "no_logo") stub.logoAvailable = false;
})();
