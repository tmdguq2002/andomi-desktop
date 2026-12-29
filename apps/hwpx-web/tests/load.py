"""Run from repo root: python3 apps/hwpx-web/tests/load.py [binary [local.hwpx ...]].

Optional local documents go only to loopback check and polish-targets.
"""
import io
import json
import socket
import subprocess
import struct
import sys
import threading
import time
import zipfile
import zlib
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/hwpx-web"
local = "127.0.0.1"
MiB = 1024**2


class Models(BaseHTTPRequestHandler):
    def do_GET(self):
        if "office" in self.headers["authorization"]:
            time.sleep(.3)
        self.send_response(200 if self.headers["authorization"].endswith("valid") else 401)
        self.end_headers()

    def log_message(self, *args):
        pass


def slow_hwp():
    # The repository fixture has a single FAT sector (20) and the Section0
    # directory entry at sector 17. Move that stream out of the mini FAT.
    data = bytearray(Path("tests/fixtures/hwp/experimental_text_3p.hwp").read_bytes())
    assert len(data) == 11264
    entry = 18*512
    assert data[entry:entry+16] == "Section0".encode("utf-16le")
    original = zlib.decompress(data[10*512+18*64:][:432], -15)
    header = bytearray(original[351:379])
    struct.pack_into("<I", header, 4, 2)
    text = struct.pack("<I", 67 | (1 << 10) | (4 << 20)) + "a\r".encode("utf-16le")
    paragraph = header + text + original[483:495]
    stream = zlib.compress(original[:351] + paragraph*99999, 9)[2:-4]
    first = len(data)//512-1
    count = (len(stream)+511)//512
    struct.pack_into("<IQ", data, entry+116, first, len(stream))
    for sector in range(first, first+count):
        nxt = sector+1 if sector+1 < first+count else 0xfffffffe
        struct.pack_into("<I", data, 21*512+4*sector, nxt)
    assert len(data)+len(stream) <= 26*1024
    return bytes(data+stream).ljust(26*1024, b"\0")


def fixture(blank, size, count=0, text=4):
    buf = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(blank)) as src, zipfile.ZipFile(buf, "w") as dst:
        for name in src.namelist():
            data = src.read(name)
            if name.endswith("section0.xml") and count:
                pos = data.rindex(b"</hp:p>") + 7
                para = b'<hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>test</hp:t></hp:run></hp:p>'
                data = data[:pos] + para.replace(b"test", b"a"*text) * count + data[pos:]
            dst.writestr(name, data, zipfile.ZIP_DEFLATED)
        # Include stored binary data up to the reproduction size (two ZIP
        # name fields, local and central headers, end-of-directory record).
        name = "BinData/large.jpg"
        overhead = 30 + 46 + 2*len(name) + 22 + sum(46+len(n.encode()) for n in dst.namelist())
        padding = size - buf.tell() - overhead
        dst.writestr(name, bytes(padding))
    return buf.getvalue()


def call(path, headers, data=None):
    conn = HTTPConnection(local, port, timeout=35)
    try:
        try:
            conn.request("GET" if data is None else "POST", path, data, headers)
        except BrokenPipeError:
            # The server may send busy and close before the upload completes.
            pass
        res = conn.getresponse()
        return res.status, res.getheader("set-cookie"), res.read()
    finally:
        conn.close()


def login(ip, key="valid"):
    headers = {"Origin": origin, "Content-Type": "application/json", "X-Hwpx-Client-IP": ip}
    body = json.dumps(dict(provider="openai", key="k"*24 + key))
    status, cookie, _ = call("/auth/key", headers, body)
    if status != 200:
        return status
    headers["Cookie"] = cookie.split(";")[0]
    headers["X-Hwpx-Csrf"] = json.loads(call("/api/session", headers)[2])["csrf"]
    headers["Content-Type"] = "application/octet-stream"
    return headers


def check(i, data):
    return call("/api/doc/check", users[i], data)[0]


def partial(headers, data):
    conn = HTTPConnection(local, port, timeout=10)
    conn.request("POST", "/api/doc/check", data[:2], {**headers, "Content-Length": str(len(data))})
    return conn


def slow_upload(headers, data):
    # Longer than the old 60s wall-clock deadline, without a 3s idle gap.
    start = time.monotonic()
    conn = partial(headers, data)
    try:
        for i in range(31):
            time.sleep(2)
            try:
                conn.send(data[2+i:3+i] if i < 30 else data[32:])
            except BrokenPipeError:
                break
        status = conn.getresponse().status
        print("slow upload", status, round(time.monotonic()-start, 3), "s")
        return status == 200
    finally:
        conn.close()


def stalls(pool, account, other, data):
    start = time.monotonic()
    held = [partial(user, data) for user in account]
    try:
        time.sleep(.2)
        t = time.monotonic()
        status = check(other, data)
        elapsed = time.monotonic()-t
        def response(conn):
            try:
                return conn.getresponse().status
            except TimeoutError:
                return None
        codes = list(pool.map(response, held))
        total = time.monotonic()-start
        print("stalls", codes, round(total, 3), "s, other", status, round(elapsed, 3), "s")
        return 504 in codes and set(codes) <= {409,504} and total < 9 and status == 200 and elapsed < 2
    finally:
        for conn in held:
            conn.close()


def competing(pool, label, data, blank):
    key = label+"valid"
    group = [login(office, key) for _ in range(6)]
    # Document traffic shares the office address, including the small check.
    for user in group:
        user["X-Hwpx-Client-IP"] = users[2]["X-Hwpx-Client-IP"]
    start = time.monotonic()
    jobs = [pool.submit(call, "/api/doc/check", u, data) for u in group]
    time.sleep(.25)
    t = time.monotonic()
    other = check(2, blank)
    elapsed = time.monotonic()-t
    codes = [job.result()[0] for job in jobs]
    fresh = login(office, key)
    retry = call("/api/doc/check", fresh, blank)[0]
    print(label, len(data), codes, round(time.monotonic()-start, 3), "s, other", other,
          round(elapsed, 3), "s, new session", retry)
    # With no competing worker the 163 KiB sample can finish just under
    # 20 seconds. Only an actual timeout should cool down a new session.
    finished = [code for code in codes if code != 409]
    isolated = other == 200 and elapsed < 2 and len(finished) == 1
    if finished == [200] and label == "HWPX":
        return isolated and retry == 200
    return isolated and finished == [504] and retry == 409


def peak():
    return int(Path(f"/proc/{server.pid}/status").read_text().split("VmHWM:")[1].split()[0])/1024


def measure(data):
    start = time.monotonic()
    child = subprocess.run(["/usr/bin/time", "-f", "%M", "timeout", "20",
                            binary, "doc-worker", "check"], input=data, capture_output=True)
    elapsed = time.monotonic()-start
    rss = int(child.stderr.splitlines()[-1])/1024
    print(len(data), "bytes", rss, "MiB", round(elapsed, 3), "s", flush=True)
    return b'"too_large"' in child.stdout and elapsed < 5 and rss < 768


with socket.socket() as sock:
    sock.bind((local, 0))
    port = sock.getsockname()[1]
origin = f"http://{local}:{port}"
fake = ThreadingHTTPServer((local, 0), Models)
threading.Thread(target=fake.serve_forever, daemon=True).start()
api = f"http://{local}:{fake.server_port}"
server = subprocess.Popen([binary], stderr=subprocess.DEVNULL, env=dict(
    HWPX_LISTEN=f"{local}:{port}", HWPX_PUBLIC_URL=origin+"/",
    HWPX_TEST_ISSUER=api, HWPX_TEST_API=api, HWPX_ASSETS="target/hwpx-web"))
try:
    for _ in range(100):
        try:
            call("/healthz", {})
            break
        except ConnectionRefusedError:
            time.sleep(.02)
    office = "192.0.2.1"
    users = [login(office, f"{i}valid") for i in range(3)]
    blank = call("/api/doc/blank", users[0])[2]
    large = fixture(blank, 20*MiB)
    assert len(large) == 20*MiB
    small = fixture(blank, 67*1024, 100000)
    bomb = fixture(blank, 235*1024, 1, 210*MiB)
    results = {}
    with ThreadPoolExecutor(40) as pool:
        before = peak()
        start = time.monotonic()
        codes = list(pool.map(lambda _: check(0, large), range(40)))
        print("burst", before, peak(), "MiB", round(time.monotonic()-start, 3), "s", flush=True)
        # The static files are in memory from the start; count only the growth.
        results["burst"] = peak()-before < 83 and 200 in codes and set(codes) <= {200,409}
        jobs = [pool.submit(check, i, small) for i in range(2)]
        time.sleep(.1)
        start = time.monotonic()
        third = check(2, blank)
        print("third", third, round(time.monotonic()-start, 3), "s", flush=True)
        results["third"] = [j.result() for j in jobs] == [413,413] and third == 200
        results["normal"] = list(pool.map(lambda i: check(i, large), range(3))) == [200]*3
        # All six sessions belong to one account, on the same IP as users[2].
        group = [login(office, "sharedvalid") for _ in range(6)]
        conn = partial(group[0], blank)
        time.sleep(.1)
        queued = pool.submit(call, "/api/doc/check", group[1], blank)
        time.sleep(.3)
        waited = not queued.done()
        conn.send(blank[2:])
        results["shared"] = conn.getresponse().status == queued.result()[0] == 200 and waited
        conn.close()
        results["stalls"] = stalls(pool, group, 2, blank)
        time.sleep(.3)
        streaming = pool.submit(slow_upload, users[0], blank)
        samples = [("30000", fixture(blank, 1024*1024, 30000))]
        samples.extend((f"real{i}", Path(path).read_bytes()) for i, path in enumerate(sys.argv[2:]))
        for name, document in samples:
            for op in ("check", "polish-targets"):
                # A timeout on one sample must not mask the next result.
                user = login(office, name+op+"valid")
                t = time.monotonic()
                status = call("/api/doc/"+op, user, document)[0]
                print(name, op, status, round(time.monotonic()-t, 3), "s")
                results[name+op] = status == 200
        # Separate addresses for the old server's 20-attempt counter.
        office = "192.0.2.2"
        results["HWP"] = competing(pool, "HWP", slow_hwp(), blank)
        results["HWPX"] = competing(pool, "HWPX", fixture(blank, 163*1024, 19000, 340), blank)
        office = "192.0.2.3"
        t = time.monotonic()
        entrants = list(pool.map(lambda i: login(office, f"office{i}valid"), range(12)))
        successes = sum(isinstance(user, dict) for user in entrants)
        print("office", successes, "/12", round(time.monotonic()-t, 3), "s")
        results["office"] = successes == 12
        extra = sum(isinstance(login(office, f"more{i}valid"), dict) for i in range(25))
        print("extra", extra, "/25")
        results["more"] = extra == 25
        results["failures"] = [login(office, "bad") for _ in range(21)] == [400]*20+[429]
        # A burst of fake credentials must not race past the per-address limit.
        attempts = list(pool.map(lambda _: login("192.0.2.4", "bad"), range(24)))
        results["concurrent failures"] = sorted(attempts) == [400]*20+[429]*4
        results["slow upload"] = streaming.result()
    # Use a fresh address for each group of failed key checks.
    for i in range(5):
        for _ in range(20):
            login(f"198.51.100.{i}", "bad")
    results["independent"] = isinstance(login("203.0.113.1"), dict)
    results["ipv6"] = [login(f"2001:db8::{i}", "bad") for i in range(21)] == [400]*20+[429]
    results["paragraphs"] = measure(small)
    results["expansion"] = measure(bomb)
    print(results)
    assert all(results.values())
finally:
    server.terminate()
    server.wait()
    fake.shutdown()
