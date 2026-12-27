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
    subscriptions: [],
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
  function same(a,b) {
    if (a === b) return true;
    if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
    return Array.isArray(a) === Array.isArray(b) && Object.keys(a).length === Object.keys(b).length &&
      Object.keys(a).every(k => Object.hasOwn(b,k) && same(a[k],b[k]));
  }
  const handlers = {
    docs_status: a => (keys(a, []), {...stub.status}),

    docs_rules: a => (keys(a, []), {name: "임시 기본값(공사 서식 확인 전)", source: "default",
      levels: [["l1", "□", "휴먼명조", 15], ["l2", "○", "휴먼명조", 15], ["l3", "−", "휴먼명조", 15], ["l4", "·", "휴먼명조", 15], ["note", "*", "중고딕", 13], ["ref", "※", "중고딕", 13]]
        .map(([id, symbol, font, size]) => ({id, symbol, font, size})), ...(stub.rulesWarning ? {warning: stub.rulesWarning} : {})}),
    docs_check: a => {
      keys(a, ["data"]);
      if (!a.data || !atob(a.data)) throw "invalid_file";
      return stub.checkReply ? stub.checkReply() : stub.report;
    },
    docs_create: a => (keys(a,[]), stub.blank),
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
    docs_flow_step: args => {
      keys(args,["state","action"]);
      const steps = stub.flow.steps;
      const index = steps.findIndex((step,i) =>
        same(args.state,i ? steps[i-1].result.state : null) && same(args.action,step.action));
      if (index < 0) throw "stub_contract";
      return structuredClone(steps[index].result);
    },
    docs_draft: async args => {
      keys(args,["id","state","revise"]);
      const {id,state,revise} = args;
      const {steps,events,draft} = stub.flow;
      if (!stub.agreed) throw "consent_required";
      if (!/^[a-f0-9-]{36}$/.test(id)) throw "stub_contract";
      if (revise !== null) {
        keys(revise,["previous","input"]);
        if (!same(state,draft.state) || !same(revise.previous,draft.document) || !revise.input) throw "stub_contract";
      } else if (!same(state,steps.at(-1).result.state) || state.phase !== "draft") throw "stub_contract";
      const {draftError,holdDraft} = stub;
      if (holdDraft) await holdDraft;
      for (const {after,event} of events) {
        if (after) await wait(after);
        stub.emit("docs://draft",{...event,id});
      }
      await wait(sendDelay);
      if (draftError) throw draftError;
      return structuredClone(draft);
    },
    docs_ai_send: async p => {
      if (!stub.agreed) throw "consent_required";
      stub.sent = (stub.sent || 0) + 1;
      await wait(sendDelay);
      keys(p,["templateId","fields","selection"]);
      if (p.templateId==="polish") return {replacement:"시설을 점검합니다."};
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
