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
    emit(name, payload) { if (name === "docs://cleared") live = null; for (const fn of listeners[name] || []) fn({event: name, payload}); },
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
  let previousDraft, live;
  async function replay(args, writing) {
    keys(args,["id","state","text"]);
    const {id,state,text} = args;
    if (!stub.agreed) throw "consent_required";
    if (!/^[a-f0-9-]{36}$/.test(id)) throw "stub_contract";
    const {turns,draft} = stub.flow;
    const expected = draft.text === null ? turns.at(-1)?.result.state : previousDraft;
    const item = writing ? same(state,expected) && draft : turns.find((t,i) =>
      same(state,i ? turns[i-1].result.state : null) && text === t.text);
    if (!item || item.text !== text) throw "stub_contract";
    const {draftError,holdDraft} = stub;
    if (writing) live = {id,rev:0,views:item.views};
    if (writing && holdDraft) await holdDraft;
    for (const {after,event,hold} of item.events) {
      if (hold) await hold;
      if (after) await wait(after);
      if (writing && live?.id !== id) throw "cancelled";
      if (writing && event.kind === "rev") live.rev = event.rev;
      stub.emit(writing ? "docs://draft" : "docs://chat",{...event,id});
    }
    if (writing) {
      if (stub.holdResult) await stub.holdResult;
      await wait(sendDelay);
      if (live?.id !== id) throw "cancelled";
      live = null;
      if (draftError) throw draftError;
      previousDraft = item.result.state;
    }
    return structuredClone(item.result);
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
    docs_live_warm: a => (keys(a,[]),stub.warm ?? stub.flow.draft.views[0].data),
    docs_draft_view: async a => {
      keys(a,["id","after"]);
      if (a.after && stub.holdView) await stub.holdView;
      if (live?.id !== a.id || !stub.agreed) return null;
      return live.views.findLast(v => v.rev > a.after && v.rev <= live.rev) ?? null;
    },
    docs_chat: args => replay(args,false),
    docs_draft: args => replay(args,true),
    docs_ai_send: async p => {
      if (!stub.agreed) throw "consent_required";
      stub.sent = (stub.sent || 0) + 1;
      if (stub.holdSend) await stub.holdSend;
      await wait(sendDelay);
      keys(p,["templateId","fields","selection"]);
      if (p.templateId==="polish") return {replacement:"시설을 점검합니다."};
      throw "invalid_input";
    },
    docs_ai_cancel: a => (keys(a, []), live = null, "ok"),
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
