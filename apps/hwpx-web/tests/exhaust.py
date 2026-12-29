"""Can one person take the server away from everyone else?

Run from repo root: python3 apps/hwpx-web/tests/exhaust.py [binary [open files]].
The open file limit defaults to the one in the service file.
"""
import json
import re
import resource
import socket
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

local = "127.0.0.1"
binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/hwpx-web"
service = Path("apps/hwpx-web/deploy/hwpx-web.service").read_text()
files = int(sys.argv[2]) if len(sys.argv) > 2 else int(re.search(r"^LimitNOFILE=(\d+)", service, re.M)[1])
hard = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
resource.setrlimit(resource.RLIMIT_NOFILE, (min(hard, 8192), hard))

line = "시설물 점검 결과와 조치 계획을 정리한 내용입니다. " * 3
large = json.dumps({"type": "report", "title": "점검 계획", "sections": [
    {"title": f"점검 {i}", "blocks": [{"circle": line} for _ in range(12)]} for i in range(15)
]}, ensure_ascii=False)
hold = threading.Event()


class OpenAI(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()

    def do_POST(self):
        self.rfile.read(int(self.headers["content-length"]))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        # Everything but the end, so the draft stays open.
        event = {"type": "response.output_text.delta", "delta": large[:-3]}
        self.wfile.write(f"data: {json.dumps(event)}\n\n".encode())
        self.wfile.flush()
        hold.wait(120)

    def log_message(self, *args):
        pass


def connect(timeout=10):
    return HTTPConnection(local, port, timeout=timeout)


def call(path, headers={}, data=None, timeout=10):
    conn = connect(timeout)
    try:
        conn.request("GET" if data is None else "POST", path, data, headers)
        res = conn.getresponse()
        return res.status, res.getheader("set-cookie"), res.read()
    except OSError:
        return 0, None, b""
    finally:
        conn.close()


def login(ip, key):
    headers = {"Origin": origin, "Content-Type": "application/json", "X-Hwpx-Client-IP": ip}
    status, cookie, _ = call("/auth/key", headers, json.dumps(dict(provider="openai", key="k"*24+key)))
    if status != 200:
        return None
    headers["Cookie"] = cookie.split(";")[0]
    headers["X-Hwpx-Csrf"] = json.loads(call("/api/session", headers)[2])["csrf"]
    return headers


serial = 0


def others():
    """What everyone else does, and the slowest of it."""
    global serial
    serial += 1
    worst, good = 0, True
    for work in (
        lambda: call("/")[0] == 200,
        lambda: call("/api/session", user)[0] == 200,
        lambda: call("/api/doc/blank", user)[0] == 200,
        lambda: login("203.0.113.9", f"new{serial}") is not None,
    ):
        start = time.monotonic()
        good &= work()
        worst = max(worst, time.monotonic()-start)
    return good and worst < 2, round(worst, 3)


def rss():
    return int(Path(f"/proc/{server.pid}/status").read_text().split("VmRSS:")[1].split()[0])/1024


def downloads():
    wasm = next(Path("target/hwpx-web/studio/assets").glob("rhwp_bg-*.wasm")).name
    before, held = rss(), []
    try:
        for _ in range(65):
            sock = socket.socket()
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            sock.connect((local, port))
            sock.sendall(f"GET /studio/assets/{wasm} HTTP/1.1\r\nHost: x\r\n\r\n".encode())
            held.append(sock)
        time.sleep(2)
        grown = rss()-before
        ok, worst = others()
        print("65 stalled downloads:", round(before), "->", round(before+grown), "MiB, others", ok, worst, "s")
        return ok and grown < 600
    finally:
        for sock in held:
            sock.close()


def bodies():
    held = []
    head = f"POST /auth/key HTTP/1.1\r\nHost: x\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: 99\r\n\r\n{{"
    try:
        for _ in range(1100):
            sock = socket.create_connection((local, port), timeout=20)
            sock.sendall(head.encode())
            held.append(sock)
        time.sleep(1)
        ok, worst = others()
        start = time.monotonic()
        try:
            ended = b"connection" in held[0].recv(4096)
        except OSError:
            ended = False
        print("1100 stalled bodies: others", ok, worst, "s, ended", ended, round(time.monotonic()-start, 1), "s")
        return ok and ended
    finally:
        for sock in held:
            sock.close()


def previews():
    me = login("192.0.2.1", "drafter")
    assert call("/api/ai/consent", me, b'{"agreed":true}')[0] == 200
    draft = "55ee611e-5a99-46cf-b727-d3c852bd4bab"
    state = {"v": 2, "messages": [{"role": "user", "text": "점검"}, {"role": "assistant", "text": "[[작성]]"}], "document": None}
    conn = connect(120)
    conn.request("POST", "/api/ai/draft", json.dumps(dict(id=draft, format="general", state=state, text=None)), me)
    conn.getresponse()
    view = f"/api/ai/drafts/{draft}/view?after=0"
    start = time.monotonic()
    while not json.loads(call(view, me, timeout=60)[2] or b"null"):
        assert time.monotonic()-start < 60, "no preview"
        time.sleep(.1)
    results = []
    with ThreadPoolExecutor(64) as pool:
        # The callers give up at once; work already started goes on.
        jobs = []
        end = time.monotonic()+20
        while time.monotonic() < end:
            jobs += [pool.submit(call, view, me, None, .1) for _ in range(60)]
            time.sleep(1)
            if len(jobs) % 300 < 60:
                results.append(others())
    results.append(others())
    conn.close()
    print("60 previews a second:", len(large.encode())//1024, "KB draft, others", results)
    return all(ok for ok, _ in results)


with socket.socket() as sock:
    sock.bind((local, 0))
    port = sock.getsockname()[1]
origin = f"http://{local}:{port}"
fake = ThreadingHTTPServer((local, 0), OpenAI)
fake.daemon_threads = True
threading.Thread(target=fake.serve_forever, daemon=True).start()
api = f"http://{local}:{fake.server_port}"
server = subprocess.Popen([binary], stderr=subprocess.DEVNULL, env=dict(
    HWPX_LISTEN=f"{local}:{port}", HWPX_PUBLIC_URL=origin+"/",
    HWPX_TEST_ISSUER=api, HWPX_TEST_API=api, HWPX_ASSETS="target/hwpx-web"),
    preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_NOFILE, (files, max(files, hard))))
try:
    for _ in range(200):
        if call("/healthz")[0] == 200:
            break
        time.sleep(.05)
    user = login("203.0.113.1", "user")
    results = {test.__name__: test() for test in (downloads, bodies, previews)}
    print(results)
    assert all(results.values())
finally:
    hold.set()
    server.kill()
    server.wait()
