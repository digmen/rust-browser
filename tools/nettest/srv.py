#!/usr/bin/env python3
"""Сетевой стенд: локальный HTTP-сервер сценариев (Python 3, без зависимостей).

Запуск:  python3 tools/nettest/srv.py [--port 8765] [--host 127.0.0.1]   (порт 0 — свободный, печатается «PORT n»)

Каждый сценарий — страница /s/<имя>. Страница сама ходит на служебные адреса /r/... и пишет итог в document.title
в виде «RESULT {json}» (все не-ASCII символы экранированы, чтобы итоги Chrome и нашего браузера сравнивались побайтно).
Сервер ведёт журнал того, что ему пришло (метод, путь, заголовки запроса в порядке прихода, номер соединения клиента),
что он ответил (статус, размер, кодировка) и сколько это заняло. Один и тот же журнал снимается и с Chrome, и с нашего
браузера: так сравнение не зависит от того, что каждый клиент про себя рассказывает.

Служебные адреса:  /__log (журнал JSON)  /__reset (очистить журнал и счётчики)  /__scenarios (список)  /__health.

Кодировки тела: gzip, deflate (zlib и «сырой» deflate), br, zstd. Если в Python есть модули brotli / compression.zstd
(3.14+) — используются они; иначе br и zstd отдаются валидным потоком из «несжатых» блоков (размер не уменьшается,
но клиент обязан его распаковать). Что именно использовано, видно в /__scenarios (поле codecs).

Не-цели: TLS (https) не поднимается, поэтому настоящий mixed content (http-ресурс на https-странице) здесь не проверить;
loopback у Chrome всё равно считается «потенциально безопасным». Сценарий mixed проверяет только разбор ссылок
(абсолютные http, «//хост», другой хост-имя) и кросс-источниковые подресурсы.
"""
import argparse
import gzip
import json
import struct
import sys
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit, parse_qs

# ---------------------------------------------------------------- кодеки

try:
    import brotli as _brotli  # type: ignore
except Exception:
    _brotli = None
try:
    from compression import zstd as _zstd  # type: ignore  # Python 3.14+
except Exception:
    _zstd = None


def brotli_stored(data: bytes) -> bytes:
    """Валидный поток brotli из несжатых мета-блоков (RFC 7932, ISUNCOMPRESSED=1)."""
    out = bytearray()
    pos = 0
    first = True
    n = len(data)
    while pos < n:
        size = min(65536, n - pos)
        m = size - 1
        if first:
            # биты (LSB первыми): WBITS 0 | ISLAST 0 | MNIBBLES 00 | MLEN-1 (16 бит) | ISUNCOMPRESSED 1  = 21 бит
            bits = 0 | (0 << 1) | (0 << 2) | (m << 4) | (1 << 20)
            out += bits.to_bytes(3, "little")
            first = False
        else:
            # ISLAST 0 | MNIBBLES 00 | MLEN-1 (16) | ISUNCOMPRESSED 1 = 20 бит
            bits = 0 | (0 << 1) | (m << 3) | (1 << 19)
            out += bits.to_bytes(3, "little")
        out += data[pos:pos + size]
        pos += size
    if first:
        # пустое тело: WBITS 0 | ISLAST 1 | ISLASTEMPTY 1 = 3 бита
        return bytes([0x06])
    out.append(0x03)  # ISLAST 1 | ISLASTEMPTY 1
    return bytes(out)


def zstd_raw(data: bytes) -> bytes:
    """Валидный кадр zstd из «сырых» блоков (RFC 8878)."""
    out = bytearray(b"\x28\xb5\x2f\xfd")
    out.append(0xA0)  # Single_Segment, размер содержимого в 4 байтах
    out += struct.pack("<I", len(data))
    pos = 0
    n = len(data)
    if n == 0:
        out += (1).to_bytes(3, "little")
        return bytes(out)
    while pos < n:
        size = min(131072, n - pos)
        last = 1 if pos + size >= n else 0
        out += (last | (0 << 1) | (size << 3)).to_bytes(3, "little")
        out += data[pos:pos + size]
        pos += size
    return bytes(out)


def encode(codec: str, data: bytes) -> bytes:
    if codec == "gzip":
        return gzip.compress(data, 6, mtime=0)
    if codec == "deflate":  # по RFC 9110 это zlib-обёртка
        return zlib.compress(data, 6)
    if codec == "deflate-raw":  # «сырой» deflate, как отдают некоторые старые серверы
        c = zlib.compressobj(6, zlib.DEFLATED, -15)
        return c.compress(data) + c.flush()
    if codec == "br":
        return _brotli.compress(data) if _brotli else brotli_stored(data)
    if codec == "zstd":
        return _zstd.compress(data) if _zstd else zstd_raw(data)
    raise ValueError(codec)


CODEC_HEADER = {"gzip": "gzip", "deflate": "deflate", "deflate-raw": "deflate", "br": "br", "zstd": "zstd"}


def codecs_info():
    return {
        "gzip": "zlib", "deflate": "zlib", "deflate-raw": "zlib",
        "br": "модуль brotli" if _brotli else "несжатые блоки (валидный поток)",
        "zstd": "compression.zstd" if _zstd else "несжатые блоки (валидный поток)",
    }


# ---------------------------------------------------------------- состояние

LOCK = threading.Lock()
LOG = []
STATE = {"t0": time.monotonic(), "counters": {}}
SCENARIOS = {}  # имя -> (описание, функция)
CP1251_SAMPLE = "Привет, мир! Съешь ещё этих мягких французских булок."


def reset():
    with LOCK:
        LOG.clear()
        STATE["t0"] = time.monotonic()
        STATE["counters"].clear()


def counter(name):
    with LOCK:
        STATE["counters"][name] = STATE["counters"].get(name, 0) + 1
        return STATE["counters"][name]


def scenario(name, desc):
    def deco(fn):
        SCENARIOS[name] = (desc, fn)
        return fn
    return deco


def big_bytes(n: int) -> bytes:
    block = bytes(((i * 31 + 7) & 255) for i in range(256))
    return (block * (n // 256 + 1))[:n]


def json_bytes(o):
    return json.dumps(o, ensure_ascii=True, sort_keys=True).encode()


# 1x1 прозрачный PNG
PNG = bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000001e221bc330000000049454e44ae426082")


def wav_silence(ms=1000, rate=8000):
    n = rate * ms // 1000
    data = b"\x80" * n
    hdr = b"RIFF" + struct.pack("<I", 36 + n) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, rate, rate, 1, 8) + b"data" + struct.pack("<I", n)
    return hdr + data


# ---------------------------------------------------------------- шаблон страницы

RUNNER = r"""
var RES = {}, TESTS = [];
function T(name, fn) { TESTS.push([name, fn]); }
function esc(s) { return s.replace(/[\u007f-\uffff]/g, function (c) { return '\\u' + ('0000' + c.charCodeAt(0).toString(16)).slice(-4); }); }
function fin() {
  var s; try { s = esc(JSON.stringify(RES)); } catch (e) { s = '"json-error"'; }
  document.title = 'RESULT ' + s;
}
function sleep(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
function hdrs(r) { var o = {}; ['content-type', 'content-encoding', 'content-length', 'content-range', 'accept-ranges', 'etag', 'retry-after', 'x-demo'].forEach(function (k) { var v = r.headers.get(k); if (v !== null) o[k] = v; }); return o; }
function other() { return location.protocol + '//' + (location.hostname === '127.0.0.1' ? 'localhost' : '127.0.0.1') + ':' + location.port; }
function part() { var s; try { s = esc(JSON.stringify(RES)); } catch (e) { s = '"json-error"'; } return s; }
function run() {
  // тесты идут по одному; таймера на тест нет (часы нашего движка виртуальные и срабатывают раньше сети). Комментарий только ASCII-совместимый для koi8-r.
  // После каждого теста в заголовок пишется PARTIAL json, в конце RESULT json: если что-то повисло, видно что именно. Только ASCII: страница отдаётся и в koi8-r, и в utf-16.
  var i = 0;
  function next() {
    if (i >= TESTS.length) { fin(); return; }
    var t = TESTS[i++], done = false;
    var fin1 = function (v) { if (done) return; done = true; RES[t[0]] = v; document.title = 'PARTIAL ' + part(); next(); };
    try { Promise.resolve(t[1]()).then(fin1, function (e) { fin1('ERR:' + ((e && e.name) || String(e))); }); }
    catch (e) { fin1('THROW:' + ((e && e.name) || String(e))); }
  }
  next();
}
"""


def page(title, body="", script="", head="", doctype=True, nonce=""):
    return ("<!DOCTYPE html>\n" if doctype else "") + (
        "<html><head><meta charset=\"utf-8\"><title>%s</title>%s</head><body>%s"
        "<script%s>%s\n%s\nrun();</script></body></html>" % (title, head, body, (' nonce="%s"' % nonce) if nonce else "", RUNNER, script))


# ---------------------------------------------------------------- обработчик

class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "nettest/1"

    def log_message(self, *a):  # тишина на stderr
        pass

    # ---- журнал
    def _begin(self):
        self._t_start = time.monotonic()
        self._status = 0
        self._sent = 0
        self._enc = ""
        self._resp_headers = []
        n = int(self.headers.get("Content-Length") or 0)
        self.req_body = self.rfile.read(n) if n else b""
        self.u = urlsplit(self.path)
        self.q = parse_qs(self.u.query)

    def _end(self):
        t0 = STATE["t0"]
        e = {
            "method": self.command, "path": self.path, "host": self.headers.get("Host", ""),
            "conn": self.client_address[1], "req_headers": [[k, v] for k, v in self.headers.items()],
            "req_body_len": len(self.req_body), "status": self._status, "resp_bytes": self._sent,
            "encoding": self._enc, "resp_headers": self._resp_headers,
            "t_start_ms": round((self._t_start - t0) * 1000), "t_ms": round((time.monotonic() - self._t_start) * 1000),
        }
        with LOCK:
            e["n"] = len(LOG) + 1
            LOG.append(e)

    # ---- ответ
    def reply(self, status=200, body=b"", ctype=None, headers=(), enc=None, chunked=False, chunk=0, gap=0.0,
              delay=0.0, head_len=None, close=False, cache="no-store"):
        if isinstance(body, str):
            body = body.encode("utf-8")
        if delay:
            time.sleep(delay)
        raw = body
        if enc and status not in (204, 304) and self.command != "HEAD":
            body = encode(enc, raw)
        elif enc and self.command == "HEAD":
            body = encode(enc, raw)
        self._status = status
        self.send_response(status)
        hs = [("Cache-Control", cache)] if cache else []
        if ctype:
            hs.append(("Content-Type", ctype))
        if enc:
            hs += [("Content-Encoding", CODEC_HEADER[enc]), ("Vary", "Accept-Encoding")]
            self._enc = enc
        hs += list(headers)
        if close:
            hs.append(("Connection", "close"))
            self.close_connection = True
        no_body = status in (204, 304) or self.command == "HEAD" or 100 <= status < 200
        if chunked and not no_body:
            hs.append(("Transfer-Encoding", "chunked"))
        elif status not in (204, 304):
            hs.append(("Content-Length", str(head_len if head_len is not None else len(body))))
        for k, v in hs:
            self.send_header(k, v)
        self._resp_headers = [[k, v] for k, v in hs]
        self.end_headers()
        if no_body:
            return
        if chunked:
            step = chunk or max(1, len(body) // 4 or 1)
            for i in range(0, len(body), step):
                part = body[i:i + step]
                self.wfile.write(b"%x\r\n" % len(part) + part + b"\r\n")
                self.wfile.flush()
                self._sent += len(part)
                if gap:
                    time.sleep(gap)
            self.wfile.write(b"0\r\n\r\n")
        elif gap and chunk:  # тело с задержками, но с Content-Length
            for i in range(0, len(body), chunk):
                self.wfile.write(body[i:i + chunk])
                self.wfile.flush()
                self._sent += min(chunk, len(body) - i)
                time.sleep(gap)
        else:
            self.wfile.write(body)
            self._sent = len(body)
        self.wfile.flush()

    def html(self, text, status=200, **kw):
        self.reply(status, text, "text/html; charset=utf-8", **kw)

    def js(self, text, **kw):
        self.reply(200, text, "text/javascript; charset=utf-8", **kw)

    def json(self, o, status=200, **kw):
        self.reply(status, json_bytes(o), "application/json", **kw)

    def origin_url(self, path):
        return "http://%s%s" % (self.headers.get("Host", ""), path)

    def other_host(self):
        host = self.headers.get("Host", "127.0.0.1")
        name, _, port = host.partition(":")
        return ("localhost" if name == "127.0.0.1" else "127.0.0.1") + (":" + port if port else "")

    # ---- разбор
    def handle_any(self):
        self._begin()
        try:
            self.route()
        except (BrokenPipeError, ConnectionResetError):
            self.close_connection = True
        except Exception as ex:  # ошибка самого стенда — виден в журнале как 599
            try:
                self.reply(500, "stand error: %r" % (ex,), "text/plain")
            except Exception:
                pass
        finally:
            self._end()

    do_GET = do_POST = do_PUT = do_HEAD = do_OPTIONS = do_DELETE = do_PATCH = handle_any

    def route(self):
        p = self.u.path
        if p.startswith("/__"):
            return self.service(p)
        if p == "/favicon.ico":
            return self.reply(404, b"", "text/plain")
        if p.startswith("/s/"):
            sc = SCENARIOS.get(p[3:])
            if not sc:
                return self.reply(404, "нет такого сценария", "text/plain; charset=utf-8")
            return sc[1](self)
        if p.startswith("/r/"):
            return resource(self, p[3:])
        return self.html(page("Стенд сети", "<h1>Сценарии</h1><ul>%s</ul>" % "".join(
            '<li><a href="/s/%s">%s</a> — %s</li>' % (n, n, d) for n, (d, _) in sorted(SCENARIOS.items()))))

    def service(self, p):
        if p == "/__log":
            with LOCK:
                data = list(LOG)
            return self.json({"entries": data, "counters": dict(STATE["counters"])}, cache="no-store")
        if p == "/__reset":
            reset()
            return self.json({"ok": True})
        if p == "/__scenarios":
            return self.json({"scenarios": [{"name": n, "desc": d} for n, (d, _) in sorted(SCENARIOS.items())],
                              "codecs": codecs_info()})
        if p == "/__health":
            return self.reply(200, "ok", "text/plain")
        return self.reply(404, "", "text/plain")


# ---------------------------------------------------------------- служебные ресурсы /r/...

def resource(h: H, name: str):
    q = h.q
    m = h.command
    if name.startswith("enc/"):  # /r/enc/<кодек>/<вид>
        _, codec, kind = name.split("/", 2)
        if kind == "js":
            return h.js("window.ENC_%s = 1; window.ENC_%s_text = 'ok-%s-\\u0416';" % (codec.replace("-", "_"), codec.replace("-", "_"), codec), enc=codec)
        if kind == "css":
            return h.reply(200, ".enc-%s { color: rgb(1, 2, 3); }\n" % codec, "text/css", enc=codec)
        if kind == "json":
            return h.json({"codec": codec, "text": "закодировано " + codec, "n": list(range(50))}, enc=codec)
        if kind == "big":
            return h.reply(200, big_bytes(300000), "application/octet-stream", enc=codec)
    if name == "chunked.json":
        return h.reply(200, json_bytes({"chunked": True, "pad": "x" * 600}), "application/json", chunked=True, chunk=100, gap=0.05)
    if name == "cookie-echo":
        return h.json({"cookie": h.headers.get("Cookie", "")})
    if name == "only/echo":
        return h.json({"cookie": h.headers.get("Cookie", "")})
    if name == "echo":
        return h.json({"method": m, "body": h.req_body.decode("utf-8", "replace"), "ctype": h.headers.get("Content-Type", ""),
                       "path": h.path})
    if name.startswith("redir/"):  # /r/redir/<код>[?to=/r/echo]
        code = int(name.split("/")[1])
        return h.reply(code, b"", "text/plain", headers=[("Location", q.get("to", ["/r/echo"])[0])])
    if name.startswith("chain/"):
        n = int(name.split("/")[1])
        if n <= 0:
            return h.json({"end": True})
        return h.reply(302, b"", "text/plain", headers=[("Location", "/r/chain/%d" % (n - 1))])
    if name == "cors/simple":
        return h.reply(200, "cors-simple-ok", "text/plain", headers=[("Access-Control-Allow-Origin", "*")])
    if name == "cors/none":
        return h.reply(200, "cors-none-body", "text/plain")
    if name == "cors/cred":
        o = h.headers.get("Origin", "")
        return h.json({"cookie": h.headers.get("Cookie", "")}, headers=[("Access-Control-Allow-Origin", o), ("Access-Control-Allow-Credentials", "true"), ("Vary", "Origin")])
    if name == "cors/pre":
        if m == "OPTIONS":
            return h.reply(204, b"", None, headers=[("Access-Control-Allow-Origin", "*"), ("Access-Control-Allow-Methods", "PUT, GET, OPTIONS"),
                                                    ("Access-Control-Allow-Headers", "x-test, content-type"), ("Access-Control-Max-Age", "60")])
        return h.reply(200, "pre-ok:" + h.req_body.decode("utf-8", "replace"), "text/plain", headers=[("Access-Control-Allow-Origin", "*")])
    if name == "cors/prefail":
        if m == "OPTIONS":
            return h.reply(204, b"", None, headers=[("Access-Control-Allow-Origin", "*"), ("Access-Control-Allow-Methods", "PUT")])
        return h.reply(200, "prefail-sent", "text/plain", headers=[("Access-Control-Allow-Origin", "*")])
    if name == "rate":  # первый запрос 429, потом 200
        n = counter("rate")
        if n == 1:
            return h.reply(429, "slow down", "text/plain", headers=[("Retry-After", "1")])
        return h.reply(200, "rate-ok-%d" % n, "text/plain")
    if name == "rate-always":
        return h.reply(429, "always", "text/plain", headers=[("Retry-After", "1")])
    if name.startswith("status/"):
        code = int(name.split("/")[1])
        body = b"" if code in (204, 304) else ("<html><body>status %d</body></html>" % code)
        return h.reply(code, body, "text/html; charset=utf-8")
    if name == "big":
        return h.reply(200, big_bytes(5 * 1024 * 1024), "application/octet-stream")
    if name == "big.js":
        body = "window.BIG = 1;\n/*" + "x" * (5 * 1024 * 1024) + "*/\n"
        return h.js(body)
    if name == "slow":
        ms = int(q.get("ms", ["1000"])[0])
        return h.reply(200, "slow-%d" % ms, "text/plain", delay=ms / 1000)
    if name == "slow.js":
        ms = int(q.get("ms", ["800"])[0])
        return h.js("window.SLOW = %d;" % ms, delay=ms / 1000)
    if name == "trickle":
        return h.reply(200, "0123456789" * 30, "text/plain", chunk=60, gap=0.25)
    if name.startswith("px/"):
        return h.reply(200, PNG, "image/png", headers=[("Connection", "keep-alive"), ("Keep-Alive", "timeout=5")])
    if name == "close":
        return h.reply(200, "closing", "text/plain", close=True)
    if name == "head":
        body = b"h" * 1234
        return h.reply(200, body, "text/plain", headers=[("X-Demo", "head")])
    if name == "range":
        data = big_bytes(1000)
        return ranged(h, data, "application/octet-stream")
    if name == "range.wav":
        return ranged(h, wav_silence(), "audio/wav")
    if name == "etag":
        if h.headers.get("If-None-Match") == '"v1"':
            return h.reply(304, b"", None, headers=[("ETag", '"v1"')], cache="max-age=0")
        return h.reply(200, "etag-body", "text/plain", headers=[("ETag", '"v1"')], cache="max-age=0")
    if name == "lastmod":
        lm = "Wed, 21 Oct 2015 07:28:00 GMT"
        if h.headers.get("If-Modified-Since") == lm:
            return h.reply(304, b"", None, headers=[("Last-Modified", lm)], cache="max-age=0")
        return h.reply(200, "lastmod-body", "text/plain", headers=[("Last-Modified", lm)], cache="max-age=0")
    if name == "cp1251.js":
        return h.reply(200, ("window.S1251 = '%s';" % CP1251_SAMPLE).encode("cp1251"), "text/javascript; charset=windows-1251")
    if name == "csp-report":
        return h.reply(204, b"", None)
    if name == "mixed.js":
        return h.js("window.MIXED = 1;")
    if name == "mixed.css":
        return h.reply(200, ".mixed { color: rgb(4, 5, 6); }", "text/css")
    if name == "set-cookie":
        return h.reply(200, "set", "text/plain", headers=[("Set-Cookie", "late=1; Path=/")])
    if name == "form":
        # POST → 303 → GET /s/form-done
        return h.reply(303, b"", "text/plain", headers=[("Location", "/s/form-done?got=%d" % len(h.req_body)),
                                                         ("X-Demo", h.req_body.decode("utf-8", "replace")[:60])])
    if name == "css-ok.css":
        return h.reply(200, "body { background-color: rgb(250, 250, 250); } .lnk { color: rgb(10, 11, 12); }", "text/css")
    if name == "ok.js":
        return h.js("window.OK_JS = 1;")
    if name == "xhr":
        return h.json({"xhr": True})
    return h.reply(404, "нет ресурса " + name, "text/plain; charset=utf-8")


def ranged(h: H, data: bytes, ctype: str):
    total = len(data)
    rng = h.headers.get("Range")
    base = [("Accept-Ranges", "bytes")]
    if not rng:
        return h.reply(200, data, ctype, headers=base)
    try:
        unit, _, spec = rng.partition("=")
        a, _, b = spec.strip().partition("-")
        if unit.strip() != "bytes" or "," in spec:
            raise ValueError
        if a == "":
            n = int(b)
            start, end = max(0, total - n), total - 1
        else:
            start = int(a)
            end = int(b) if b else total - 1
            end = min(end, total - 1)
        if start > end or start >= total:
            raise ValueError
    except ValueError:
        return h.reply(416, b"", None, headers=[("Content-Range", "bytes */%d" % total)] + base)
    return h.reply(206, data[start:end + 1], ctype, headers=[("Content-Range", "bytes %d-%d/%d" % (start, end, total))] + base)


# ---------------------------------------------------------------- сценарии (минимум 15)

def codec_scenario(codec):
    def f(h: H):
        c = codec
        cv = c.replace("-", "_")
        script = """
T('js', function () { return sleep(50).then(function () { return [window.ENC_%(cv)s, window.ENC_%(cv)s_text]; }); });
T('json', function () { return fetch('/r/enc/%(c)s/json').then(function (r) { return r.json().then(function (j) { return {h: hdrs(r), codec: j.codec, text: j.text, n: j.n.length}; }); }); });
T('big', function () { return fetch('/r/enc/%(c)s/big').then(function (r) { return r.arrayBuffer(); }).then(function (b) { return b.byteLength; }); });
T('css', function () { var d = document.createElement('div'); d.className = 'enc-%(c)s'; document.body.appendChild(d); return getComputedStyle(d).color; });
""" % {"c": c, "cv": cv}
        head = '<link rel="stylesheet" href="/r/enc/%s/css"><script src="/r/enc/%s/js"></script>' % (c, c)
        h.reply(200, page("enc-%s" % c, "<p>страница в кодировке %s</p>" % c, script, head), "text/html; charset=utf-8", enc=c)
    return f


for _c, _d in (("gzip", "Content-Encoding gzip: страница, скрипт, стиль, JSON, 300 КБ"),
               ("deflate", "Content-Encoding deflate (zlib и сырой): страница, скрипт, стиль, JSON"),
               ("br", "Content-Encoding br (модуль brotli или несжатые блоки)"),
               ("zstd", "Content-Encoding zstd (compression.zstd или сырые блоки)")):
    scenario(_c, _d)(codec_scenario(_c))


@scenario("deflate-raw", "deflate без zlib-обёртки (старые серверы): скрипт, JSON")
def _(h):
    script = """
T('js', function () { return sleep(50).then(function () { return [window.ENC_deflate_raw, window.ENC_deflate_raw_text]; }); });
T('json', function () { return fetch('/r/enc/deflate-raw/json').then(function (r) { return r.json(); }).then(function (j) { return j.text; }); });
"""
    h.html(page("deflate-raw", "<p>raw deflate</p>", script, '<script src="/r/enc/deflate-raw/js"></script>'))


@scenario("chunked", "Transfer-Encoding: chunked, страница и JSON кусками с паузами")
def _(h):
    script = """
T('json', function () { return fetch('/r/chunked.json').then(function (r) { return r.json(); }).then(function (j) { return [j.chunked, j.pad.length]; }); });
T('text', function () { return Promise.resolve(document.getElementById('c').textContent.length); });
"""
    h.reply(200, page("chunked", '<p id="c">%s</p>' % ("кусок " * 100), script), "text/html; charset=utf-8", chunked=True, chunk=200, gap=0.03)


@scenario("cookies", "Set-Cookie: HttpOnly, SameSite, Path, Domain, Max-Age, Expires, удаление; document.cookie и Cookie в запросах")
def _(h):
    c = counter("cookies-visit")
    host = h.headers.get("Host", "127.0.0.1").split(":")[0]
    sc = [("Set-Cookie", "plain=1; Path=/"), ("Set-Cookie", "http=2; HttpOnly; Path=/"),
          ("Set-Cookie", "lax=3; SameSite=Lax; Path=/"), ("Set-Cookie", "strict=4; SameSite=Strict; Path=/"),
          ("Set-Cookie", "maxage=5; Max-Age=3600; Path=/"), ("Set-Cookie", "dom=6; Domain=%s; Path=/" % host),
          ("Set-Cookie", "scoped=7; Path=/r/only"), ("Set-Cookie", "gone=8; Max-Age=0; Path=/"),
          ("Set-Cookie", "old=9; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/"),
          ("Set-Cookie", "none=10; SameSite=None; Path=/")]
    script = """
function names(s) { return s.split(';').map(function (x) { return x.trim().split('=')[0]; }).filter(Boolean).sort().join(','); }
T('doc1', function () { return names(document.cookie); });
T('write', function () { document.cookie = 'js=11; Path=/'; document.cookie = 'jsscoped=12; Path=/r/only'; return names(document.cookie); });
T('echo', function () { return fetch('/r/cookie-echo').then(function (r) { return r.json(); }).then(function (j) { return names(j.cookie); }); });
T('echo-only', function () { return fetch('/r/only/echo').then(function (r) { return r.json(); }).then(function (j) { return names(j.cookie); }); });
T('xhr', function () { return new Promise(function (ok) { var x = new XMLHttpRequest(); x.open('GET', '/r/cookie-echo'); x.onload = function () { ok(names(JSON.parse(x.responseText).cookie)); }; x.onerror = function () { ok('xhr-error'); }; x.send(); }); });
T('cross-omit', function () { return fetch(other() + '/r/cors/cred').then(function (r) { return r.json(); }).then(function (j) { return names(j.cookie); }, function () { return 'blocked'; }); });
T('cross-include', function () { return fetch(other() + '/r/cors/cred', {credentials: 'include'}).then(function (r) { return r.json(); }).then(function (j) { return names(j.cookie); }, function () { return 'blocked'; }); });
T('late', function () { return fetch('/r/set-cookie').then(function () { return names(document.cookie); }); });
"""
    h.reply(200, page("cookies", "<p>visit %d</p>" % c, script), "text/html; charset=utf-8", headers=sc)


@scenario("redirects", "fetch: 301/302/303/307/308 с GET и POST (метод и тело), цепочка из 5 переходов")
def _(h):
    cases = []
    for code in (301, 302, 303, 307, 308):
        cases.append(code)
    script = """
function go(code, method) {
  var opt = {method: method}; if (method === 'POST') { opt.body = 'тело=1'; opt.headers = {'Content-Type': 'text/plain;charset=UTF-8'}; }
  return fetch('/r/redir/' + code + '?to=/r/echo', opt).then(function (r) { return r.json().then(function (j) { return {st: r.status, redirected: r.redirected, url: new URL(r.url).pathname, m: j.method, body: j.body}; }); });
}
[301, 302, 303, 307, 308].forEach(function (c) {
  T('get' + c, function () { return go(c, 'GET'); });
  T('post' + c, function () { return go(c, 'POST'); });
});
T('chain5', function () { return fetch('/r/chain/5').then(function (r) { return [r.status, r.redirected, new URL(r.url).pathname]; }); });
T('manual', function () { return fetch('/r/redir/302', {redirect: 'manual'}).then(function (r) { return [r.type, r.status]; }); });
T('error', function () { return fetch('/r/redir/302', {redirect: 'error'}).then(function () { return 'followed'; }, function (e) { return 'rejected'; }); });
"""
    h.html(page("redirects", "", script))


@scenario("redir-nav", "переход верхнего уровня: 302 → /s/redir-nav-final (адрес и заголовок в итоге)")
def _(h):
    h.reply(302, b"", "text/plain", headers=[("Location", "/s/redir-nav-final?x=1")])


@scenario("redir-nav-final", "конец цепочки redir-nav (служебный)")
def _(h):
    h.html(page("конец", "<p>финал</p>", "T('loc', function () { return location.pathname + location.search; });"))


@scenario("redir-nav-301", "переход верхнего уровня: 301 + 308 подряд до /s/redir-nav-final")
def _(h):
    if h.u.query == "step=2":
        return h.reply(308, b"", "text/plain", headers=[("Location", "/s/redir-nav-final?x=2")])
    h.reply(301, b"", "text/plain", headers=[("Location", "/s/redir-nav-301?step=2")])


@scenario("cors-simple", "CORS: простой кросс-источниковый fetch (ACAO *, без ACAO, с куками), заголовок Origin")
def _(h):
    script = """
T('ok', function () { return fetch(other() + '/r/cors/simple').then(function (r) { return r.text(); }); });
T('noacao', function () { return fetch(other() + '/r/cors/none').then(function (r) { return r.text(); }, function (e) { return 'blocked:' + e.name; }); });
T('nocors', function () { return fetch(other() + '/r/cors/none', {mode: 'no-cors'}).then(function (r) { return [r.type, r.status]; }, function (e) { return 'ERR:' + e.name; }); });
T('xhr', function () { return new Promise(function (ok) { var x = new XMLHttpRequest(); x.open('GET', other() + '/r/cors/simple'); x.onload = function () { ok(x.responseText); }; x.onerror = function () { ok('xhr-blocked'); }; x.send(); }); });
"""
    h.html(page("cors-simple", "", script))


@scenario("cors-preflight", "CORS: PUT с X-Test и JSON даёт OPTIONS; провал preflight не пускает сам запрос")
def _(h):
    script = """
T('put', function () { return fetch(other() + '/r/cors/pre', {method: 'PUT', headers: {'X-Test': '1', 'Content-Type': 'application/json'}, body: '{"a":1}'}).then(function (r) { return r.text(); }, function (e) { return 'blocked:' + e.name; }); });
T('put2', function () { return fetch(other() + '/r/cors/pre', {method: 'PUT', headers: {'X-Test': '1', 'Content-Type': 'application/json'}, body: '{"b":2}'}).then(function (r) { return r.text(); }, function (e) { return 'blocked:' + e.name; }); });
T('prefail', function () { return fetch(other() + '/r/cors/prefail', {method: 'PUT', headers: {'X-Test': '1'}, body: 'x'}).then(function (r) { return r.text(); }, function (e) { return 'blocked:' + e.name; }); });
"""
    h.html(page("cors-preflight", "", script))


@scenario("ratelimit", "429 с Retry-After: 1: что видит страница (Chrome не повторяет, наш net повторяет сам)")
def _(h):
    script = """
T('first', function () { return fetch('/r/rate').then(function (r) { return [r.status, r.headers.get('retry-after')]; }); });
T('second', function () { return fetch('/r/rate').then(function (r) { return r.status; }); });
T('always', function () { return fetch('/r/rate-always').then(function (r) { return [r.status, r.headers.get('retry-after')]; }); });
"""
    h.html(page("ratelimit", "", script))


@scenario("status-sub", "статусы подресурсов: 404, 500, 204, 418, 304 без условного запроса; img и script с ошибкой")
def _(h):
    script = """
[404, 500, 204, 418].forEach(function (c) { T('s' + c, function () { return fetch('/r/status/' + c).then(function (r) { return r.text().then(function (t) { return [r.status, r.ok, t.length]; }); }); }); });
T('img404', function () { return new Promise(function (ok) { var i = new Image(); i.onload = function () { ok('load'); }; i.onerror = function () { ok('error'); }; i.src = '/r/status/404?img'; }); });
T('script500', function () { return new Promise(function (ok) { var s = document.createElement('script'); s.onload = function () { ok('load'); }; s.onerror = function () { ok('error'); }; s.src = '/r/status/500?js'; document.head.appendChild(s); }); });
"""
    h.html(page("status-sub", "", script))


@scenario("notfound", "страница верхнего уровня отвечает 404 с телом: тело показывается, заголовок виден")
def _(h):
    h.html(page("Страница 404", "<h1>не найдено</h1>", "T('loc', function () { return location.pathname; });"), status=404)


@scenario("error500", "страница верхнего уровня отвечает 500 с телом")
def _(h):
    h.html(page("Ошибка 500", "<h1>сбой сервера</h1>", "T('loc', function () { return location.pathname; });"), status=500)


@scenario("csp", "Content-Security-Policy: script-src nonce, connect-src/img-src 'self'; что режется, что нет")
def _(h):
    other = h.other_host()
    csp = "default-src 'self'; script-src 'self' 'nonce-n0nce'; img-src 'self'; connect-src 'self'"
    body = ('<script nonce="n0nce">window.A_NONCE = 1;</script><script>window.B_INLINE = 1;</script>'
            '<script src="http://%s/r/ok.js"></script><img id="xi" src="http://%s/r/px/1.png">' % (other, other))
    script = """
T('flags', function () { return sleep(300).then(function () { return {nonce: window.A_NONCE || 0, inline: window.B_INLINE || 0, ext: window.OK_JS || 0}; }); });
T('fetch-self', function () { return fetch('/r/xhr').then(function (r) { return r.status; }); });
T('fetch-other', function () { return fetch(other() + '/r/cors/simple').then(function (r) { return r.status; }, function (e) { return 'blocked:' + e.name; }); });
"""
    h.reply(200, page("csp", body, script, nonce="n0nce"), "text/html; charset=utf-8", headers=[("Content-Security-Policy", csp)])


@scenario("csp-report-only", "Content-Security-Policy-Report-Only с report-uri: ничего не режется, Chrome шлёт отчёт POST")
def _(h):
    csp = "default-src 'none'; report-uri /r/csp-report"
    body = '<script>window.B_INLINE = 1;</script>'
    script = "T('flags', function () { return sleep(500).then(function () { return {inline: window.B_INLINE || 0}; }); });"
    h.reply(200, page("csp-report-only", body, script), "text/html; charset=utf-8", headers=[("Content-Security-Policy-Report-Only", csp)])


@scenario("bigbody", "большие тела: 5 МБ fetch, скрипт 5 МБ; размеры и время")
def _(h):
    script = """
T('big', function () { return fetch('/r/big').then(function (r) { return r.arrayBuffer(); }).then(function (b) { var u = new Uint8Array(b), s = 0; for (var i = 0; i < u.length; i += 4099) s = (s + u[i]) % 65521; return [b.byteLength, s]; }); });
T('script', function () { return sleep(10).then(function () { return window.BIG || 0; }); });
"""
    h.html(page("bigbody", "", script, '<script src="/r/big.js"></script>'))


@scenario("slow", "медленные ответы: fetch 1,5 с, блокирующий скрипт 0,8 с, тело каплями 1,5 с")
def _(h):
    script = """
var t0 = Date.now();
T('slowjs', function () { return window.SLOW || 0; });
T('fetch', function () { return fetch('/r/slow?ms=1500').then(function (r) { return r.text(); }); });
T('trickle', function () { return fetch('/r/trickle').then(function (r) { return r.text(); }).then(function (t) { return t.length; }); });
T('elapsed-ok', function () { return Date.now() - t0 >= 1500; });
"""
    h.html(page("slow", "", script, '<script src="/r/slow.js?ms=800"></script>'), delay=0.3)


@scenario("keepalive", "keep-alive: 12 картинок, Connection: close посреди, затем ещё запросы; число соединений видно в журнале")
def _(h):
    imgs = "".join('<img src="/r/px/%d.png" width="16" height="16">' % i for i in range(12))
    script = """
T('load', function () { return new Promise(function (ok) { if (document.readyState === 'complete') ok(1); else addEventListener('load', function () { ok(1); }); setTimeout(function () { ok('no-load'); }, 5000); }); });
T('close', function () { return fetch('/r/close').then(function (r) { return r.text(); }); });
T('after1', function () { return fetch('/r/xhr').then(function (r) { return r.status; }); });
T('after2', function () { return fetch('/r/xhr').then(function (r) { return r.status; }); });
"""
    h.html(page("keepalive", imgs, script))


@scenario("head", "HEAD: Content-Length без тела; GET того же адреса")
def _(h):
    script = """
T('head', function () { return fetch('/r/head', {method: 'HEAD'}).then(function (r) { return r.text().then(function (t) { return [r.status, hdrs(r), t.length]; }); }); });
T('get', function () { return fetch('/r/head').then(function (r) { return r.text().then(function (t) { return [r.status, hdrs(r), t.length]; }); }); });
"""
    h.html(page("head", "", script))


@scenario("range", "Range: 0-9, открытый хвост, суффикс, неверный (416), без Range; audio-элемент")
def _(h):
    script = """
function rg(v) { var o = {}; if (v) o.headers = {Range: v}; return fetch('/r/range', o).then(function (r) { return r.arrayBuffer().then(function (b) { return [r.status, b.byteLength, hdrs(r)]; }); }); }
T('r0-9', function () { return rg('bytes=0-9'); });
T('r500-', function () { return rg('bytes=500-'); });
T('r-100', function () { return rg('bytes=-100'); });
T('bad', function () { return rg('bytes=5000-6000'); });
T('none', function () { return rg(''); });
T('audio', function () { return new Promise(function (ok) { var a = document.createElement('audio'); a.preload = 'auto'; a.onloadedmetadata = function () { ok(['meta', Math.round(a.duration * 10) / 10]); }; a.onerror = function () { ok('error'); }; a.src = '/r/range.wav'; setTimeout(function () { ok('timeout'); }, 4000); }); });
"""
    h.html(page("range", "", script))


def charset_page(title_cp, charset_hdr, meta, enc, text, extra_body="", extra_head=""):
    def f(h):
        body = ('<!DOCTYPE html><html><head>%s<title>%s</title>%s</head><body><p id="t">%s</p>'
                '<script>%s\n T("title", function () { return document.getElementById("t").textContent; });\n'
                'T("cs", function () { return (document.characterSet || document.charset || "none").toLowerCase(); });\n'
                'T("s1251", function () { return window.S1251 || "none"; });\nrun();</script>%s</body></html>'
                % (meta, text, extra_head, text, RUNNER, extra_body))
        ct = "text/html" + ("; charset=" + charset_hdr if charset_hdr else "")
        h.reply(200, body.encode(enc) if enc != "utf-16" else b"\xff\xfe" + body.encode("utf-16-le"), ct)
    return f


scenario("charset-1251", "windows-1251 в Content-Type: текст и скрипт с заголовком windows-1251")(
    charset_page("", "windows-1251", "", "cp1251", CP1251_SAMPLE, extra_head='<script src="/r/cp1251.js"></script>'))
scenario("charset-koi8r", "koi8-r в Content-Type")(charset_page("", "koi8-r", "", "koi8_r", CP1251_SAMPLE))
scenario("charset-meta", "заголовок без charset, <meta charset=windows-1251>")(
    charset_page("", "", '<meta charset="windows-1251">', "cp1251", CP1251_SAMPLE))
scenario("charset-meta-http-equiv", "заголовок без charset, <meta http-equiv=Content-Type> с koi8-r")(
    charset_page("", "", '<meta http-equiv="Content-Type" content="text/html; charset=koi8-r">', "koi8_r", CP1251_SAMPLE))
scenario("charset-utf8", "utf-8 в заголовке, текст с эмодзи")(
    charset_page("", "utf-8", "", "utf-8", CP1251_SAMPLE + " \U0001F600"))
scenario("charset-header-wins", "заголовок utf-8, meta врёт windows-1251: побеждает заголовок")(
    charset_page("", "utf-8", '<meta charset="windows-1251">', "utf-8", CP1251_SAMPLE))
scenario("charset-bom", "UTF-16LE с BOM, charset в заголовке не задан: BOM важнее")(
    charset_page("", "", "", "utf-16", CP1251_SAMPLE))


@scenario("mixed", "ссылки: абсолютный http на другое имя хоста, «//хост», относительные, пустой src; без TLS настоящего mixed content нет")
def _(h):
    other = h.other_host()
    head = ('<link rel="stylesheet" href="//%s/r/mixed.css"><script src="//%s/r/mixed.js"></script>' % (other, other))
    body = ('<img src="http://%s/r/px/mixed.png"><a id="a" href="https://example.invalid/x">https-ссылка</a>'
            '<img src="" id="empty"><div class="mixed" id="m">m</div>' % other)
    script = """
T('flags', function () { return {js: window.MIXED || 0, color: getComputedStyle(document.getElementById('m')).color}; });
T('abs', function () { return document.getElementById('a').href; });
T('proto', function () { return document.querySelector('script[src]').src.indexOf('//') >= 0; });
"""
    h.html(page("mixed", body, script, head))


@scenario("etag", "ETag и Last-Modified: повторный запрос условный (If-None-Match, If-Modified-Since), ответ 304")
def _(h):
    script = """
T('e1', function () { return fetch('/r/etag').then(function (r) { return r.text().then(function (t) { return [r.status, t, r.headers.get('etag')]; }); }); });
T('e2', function () { return fetch('/r/etag').then(function (r) { return r.text().then(function (t) { return [r.status, t]; }); }); });
T('l1', function () { return fetch('/r/lastmod').then(function (r) { return r.text(); }); });
T('l2', function () { return fetch('/r/lastmod').then(function (r) { return r.text(); }); });
"""
    h.html(page("etag", "", script))


@scenario("form-post", "форма POST application/x-www-form-urlencoded → 303 → GET /s/form-done")
def _(h):
    body = ('<form id="f" method="post" action="/r/form"><input name="a" value="1"><input name="b" value="два слова"></form>')
    h.html(page("form-post", body, "T('submit', function () { setTimeout(function () { document.getElementById('f').submit(); }, 50); return 'submitted'; });"))


@scenario("form-done", "конец form-post (служебный)")
def _(h):
    h.html(page("form-done " + h.u.query, "<p>готово</p>", "T('loc', function () { return location.pathname + location.search; });"))


@scenario("headers", "набор заголовков навигации и подресурсов: скрипт, стиль, картинка, fetch, XHR (смотреть журнал)")
def _(h):
    head = '<link rel="stylesheet" href="/r/css-ok.css"><script src="/r/ok.js"></script>'
    body = '<img src="/r/px/hdr.png" width="16" height="16">'
    script = """
T('fetch', function () { return fetch('/r/xhr').then(function (r) { return r.status; }); });
T('fetch-post', function () { return fetch('/r/echo', {method: 'POST', body: 'x=1', headers: {'Content-Type': 'application/x-www-form-urlencoded'}}).then(function (r) { return r.status; }); });
T('xhr', function () { return new Promise(function (ok) { var x = new XMLHttpRequest(); x.open('GET', '/r/xhr'); x.onload = function () { ok(x.status); }; x.onerror = function () { ok('err'); }; x.send(); }); });
T('js', function () { return window.OK_JS || 0; });
T('style-link', function () { var d = document.createElement('div'); d.className = 'lnk'; document.body.appendChild(d); return [getComputedStyle(document.body).backgroundColor, getComputedStyle(d).color]; });
T('style-inline', function () { var st = document.createElement('style'); st.textContent = '.inl { color: rgb(7, 8, 9); }'; document.head.appendChild(st); var d = document.createElement('div'); d.className = 'inl'; document.body.appendChild(d); return getComputedStyle(d).color; });
"""
    h.html(page("headers", body, script, head))


# ---------------------------------------------------------------- запуск

def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--host", default="127.0.0.1")
    a = ap.parse_args()
    ThreadingHTTPServer.daemon_threads = True
    ThreadingHTTPServer.request_queue_size = 64
    srv = ThreadingHTTPServer((a.host, a.port), H)
    print("PORT %d" % srv.server_address[1], flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    sys.exit(main())
