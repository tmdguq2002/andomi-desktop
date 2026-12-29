import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {readFileSync} from "node:fs";
import {createServer, request} from "node:http";
import {once} from "node:events";
import {setTimeout as delay} from "node:timers/promises";
import {resolve} from "node:path";

const local = "127.0.0.1";

export async function listen(handler, cleanup) {
  const server = createServer(handler);
  server.listen(0, local);
  await once(server, "listening");
  cleanup.push(async () => {
    const closed = once(server, "close");
    server.close();
    server.closeAllConnections();
    await closed;
  });
  return `http://${local}:${server.address().port}`;
}

async function freeAddress() {
  const cleanup = [];
  const url = await listen(undefined, cleanup);
  await cleanup.pop()();
  return url.slice("http://".length);
}

export async function startSite({issuer, work, cleanup, logs, caddy}) {
  const backend = await freeAddress();
  const assets = resolve("target/hwpx-web");
  const children = [];
  function run(bin, args, env, input = "") {
    const child = spawn(bin, args, {env, stdio: "pipe"});
    children.push(child);
    for (const pipe of [child.stdout, child.stderr]) pipe.on("data", chunk => logs.push(chunk));
    const closed = once(child, "close");
    cleanup.push(async () => {
      if (child.exitCode === null && !child.signalCode) child.kill();
      await closed;
    });
    child.stdin.end(input);
  }

  let siblingHits = 0, wasmHits = 0;
  const sibling = (_req, res) => {
    siblingHits++;
    res.writeHead(404).end();
  };
  let origin;
  if (caddy) {
    origin = "http://" + await freeAddress();
    const watcher = await listen(sibling, cleanup);
    const site = readFileSync(new URL("../deploy/Caddyfile.site", import.meta.url), "utf8");
    assert(site.startsWith("hwpx.ticket-signal.co.kr {\n") && site.includes("reverse_proxy 127.0.0.1:4190"));
    const rules = site.slice(site.indexOf("\n"), site.lastIndexOf("}")).replace("127.0.0.1:4190", backend);
    const config = `{
  admin off
  auto_https off
  persist_config off
}
${origin} {
  bind 127.0.0.1
  handle /accounts/* {
    reverse_proxy ${watcher.slice(7)}
  }
  handle {${rules}  }
}`;
    run("caddy", ["run", "--config", "-", "--adapter", "caddyfile"],
      {HOME: work, XDG_DATA_HOME: work, XDG_CONFIG_HOME: work}, config);
  } else {
    origin = await listen((req, res) => {
      if (req.url.startsWith("/accounts/")) return sibling(req, res);
      if (/\/rhwp_bg-.*\.wasm$/.test(req.url)) wasmHits++;
      const upstream = request({
        hostname: local, port: backend.split(":")[1], path: req.url, method: req.method,
        headers: {...req.headers, "x-hwpx-client-ip": req.socket.remoteAddress},
      }, reply => {
        res.writeHead(reply.statusCode, reply.headers);
        reply.pipe(res);
      });
      upstream.on("error", () => res.destroy());
      res.on("close", () => upstream.destroy());
      req.pipe(upstream);
    }, cleanup);
  }
  const root = origin + "/";
  run("target/debug/hwpx-web", [], {
    HWPX_LISTEN: backend, HWPX_PUBLIC_URL: root, HWPX_ASSETS: assets,
    HWPX_TEST_ISSUER: issuer, HWPX_TEST_API: issuer + "/v1",
    HWPX_CLIENT_ID: caddy ? "" : "web", HWPX_PLAN_SCOPES: "plan",
  });
  for (let i = 0; i < 100; i++) {
    assert(children.every(p => p.exitCode === null), "loopback process failed to start");
    if ((await fetch("http://" + backend + "/healthz").catch(() => null))?.ok &&
        (await fetch(root).catch(() => null))?.ok) {
      if (caddy) {
        assert.equal((await fetch(root + "healthz")).status, 404);
      }
      return {root, wasmHits: () => wasmHits, check: () => assert.equal(siblingHits, 0, "sibling requests")};
    }
    await delay(100);
  }
  throw Error("loopback server startup timed out");
}
