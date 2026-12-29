import assert from "node:assert/strict";
import {createHash, generateKeyPairSync, randomUUID, sign} from "node:crypto";
import {setTimeout as delay} from "node:timers/promises";
import {listen} from "./proxy.mjs";

const encoded = obj => Buffer.from(JSON.stringify(obj)).toString("base64url");
export const keys = {Alpha: "KEY_MARK_" + randomUUID(), Beta: "KEY_MARK_" + randomUUID()};
const token = "ACCESS_MARK_" + randomUUID();

export async function fakeOpenAI(cleanup) {
  const pair = generateKeyPairSync("rsa", {modulusLength: 2048});
  const grants = new Map();
  const calls = [];
  let checks = 0;
  let failure;
  const issuer = await listen((req, res) => {
    handle(req, res).catch(error => {
      failure = error;
      res.destroy();
    });
  }, cleanup);

  async function handle(req, res) {
    const url = new URL(req.url, issuer);
    const path = url.pathname;
    const json = (value, status = 200) =>
      res.writeHead(status, {"content-type": "application/json"}).end(JSON.stringify(value));
    let body = "";
    req.setEncoding("utf8");
    for await (const chunk of req) body += chunk;
    if (path === "/.well-known/openid-configuration") return json({
      issuer, authorization_endpoint: issuer + "/authorize", token_endpoint: issuer + "/token",
      jwks_uri: issuer + "/jwks", revocation_endpoint: issuer + "/revoke",
    });
    if (path === "/authorize") {
      const q = Object.fromEntries(url.searchParams);
      assert.equal(q.client_id, "web");
      assert.equal(q.code_challenge_method, "S256");
      assert(q.nonce && q.state && q.code_challenge);
      const callback = new URL(q.redirect_uri);
      assert.equal(callback.hostname, "127.0.0.1");
      assert.equal(callback.pathname, "/auth/callback");
      const code = "CODE_MARK_" + randomUUID();
      grants.set(code, q);
      callback.searchParams.set("state", q.state);
      callback.searchParams.set("code", code);
      return res.writeHead(302, {Location: callback.href}).end();
    }
    if (path === "/token") {
      const fields = new URLSearchParams(body);
      const code = fields.get("code");
      const grant = grants.get(code);
      assert(grant && grants.delete(code));
      assert.equal(createHash("sha256").update(fields.get("code_verifier")).digest("base64url"), grant.code_challenge);
      const iat = Math.floor(Date.now() / 1000);
      const msg = encoded({alg: "RS256", kid: "one"}) + "." + encoded({
        iss: issuer, sub: "test", name: "Gamma", aud: "web", iat, exp: iat + 3600, nonce: grant.nonce,
      });
      const signature = sign("RSA-SHA256", Buffer.from(msg), pair.privateKey).toString("base64url");
      return json({scope: "openid plan", access_token: token, expires_in: 3600, id_token: msg + "." + signature});
    }
    if (path === "/jwks") return json({
      keys: [{...pair.publicKey.export({format: "jwk"}), kid: "one", alg: "RS256", use: "sig"}],
    });
    const name = Object.entries({...keys, Gamma: token}).find(([, key]) =>
      req.headers.authorization === "Bearer " + key)?.[0];
    if (path === "/v1/models/gpt-6-luna") {
      checks++;
      assert.equal(req.method, "GET");
      assert.equal(body, "");
      if (!name) return json({error: {code: "invalid_api_key", message: req.headers.authorization}}, 401);
      return json({id: "gpt-6-luna"});
    }
    assert(name, "unexpected credential");
    if (path === "/v1/models") return json({models: [{visibility: "list", slug: "gpt-terra"}]});
    assert.equal(path, "/v1/responses");
    const {store, stream, input, instructions, model} = JSON.parse(body);
    assert.equal(model, name === "Gamma" ? "gpt-terra" : "gpt-6-luna");
    assert.equal(store, false);
    assert.equal(stream, true);
    assert(!body.includes("KEY_MARK"));
    const auc = instructions?.includes("안양도시공사");
    const kind = !instructions ? "polish" : input.at(-1).content.includes("[[JSON]]") ? "draft" : "chat";
    if (kind !== "polish") {
      assert(input.some(m => m.content.includes(name)), "wrong credential for conversation");
      for (const other of ["Alpha", "Beta", "Gamma"]) {
        if (other !== name) assert(!input.some(m => m.content.includes(other)), "mixed chat histories");
      }
    }
    calls.push({name, kind, auc});
    const doc = {
      type: "report", title: name + " 점검계획",
      ...(auc ? {style: "b", dept: "안전관리팀", summary: "시설 점검을 위한 계획입니다."} : {}),
      sections: [
        {title: "추진 개요", blocks: [{[auc ? "square" : "circle"]: name + " 현장 확인"}, {dash: "시설별 안전 점검"}]},
        {title: "일정", blocks: [{[auc ? "square" : "circle"]: "정기 확인"}]},
      ], decided: ["순서"],
    };
    const answer = kind === "polish" ? "시설을 점검합니다." : kind === "draft" ?
      JSON.stringify(doc) : "이렇게 쓰겠습니다. " + name + " 시설 점검계획입니다.";
    res.writeHead(200, {"content-type": "text/event-stream", "x-request-id": "req_" + name});
    for (const delta of answer.match(/.{1,22}/gu)) {
      res.write("data: " + JSON.stringify({type: "response.output_text.delta", delta}) + "\n\n");
      await delay(15);
    }
    if (kind === "draft") await Promise.race([name === "Gamma" ? scroll : gate, delay(15000)]);
    res.end('data: {"type":"response.completed"}\n\n');
  }
  // Keep both drafts available until the browser has checked cross-session access.
  let release, releaseScroll;
  const scroll = new Promise(resolve => { releaseScroll = resolve; });
  const gate = new Promise(resolve => { release = resolve; });
  return {issuer, calls, checks: () => checks, release, releaseScroll, check() { if (failure) throw failure; }};
}
