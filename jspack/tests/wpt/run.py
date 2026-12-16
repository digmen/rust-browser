#!/usr/bin/env python3
"""Прогон тестов web-platform-tests (testharness: .html и .any.js) в jsvm с DOM.

Тесты берутся из tree/ (скачивает fetch.sh). Встроенный сервер отдаёт файлы из tree/; .any.html собирается
из .any.js (META: script, global, variant); /resources/testharnessreport.js подменяется нашим из overlay/.
Файлы WPT не меняются. Каждый тест — отдельный запуск jsvm --open <адрес> --dom.

  run.py                      все тесты среза (dom/, url/, encoding/, html/webappapis/timers/)
  run.py --list файл          только тесты из файла (по одному пути на строку, например dom/nodes/Attr-prefix.html)
  run.py --only dom/nodes     только тесты, путь которых начинается с этого префикса
  run.py --gate               после прогона сравнить с baseline.json (падение раздела > 0.5 п.п. = ошибка, код 1)
Переменные: JSVM (путь к бинарнику jsvm), JOBS (параллельно, 4), TMO (секунд на тест, 60: часть encoding-тестов идёт около 20 с).
Результат: results/last.json (или --out файл); сводку печатает agg.py.
"""
import argparse, collections, hashlib, json, os, posixpath, re, signal, subprocess, sys, threading, time, urllib.parse
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
TREE = os.path.join(HERE, "tree")
OVERLAY = os.path.join(HERE, "overlay")
RESULTS = os.path.join(HERE, "results")
JSVM = os.environ.get("JSVM") or os.path.join(HERE, "..", "..", "target", "release", "jsvm")
HELPER_DIRS = {"resources", "support", "common"}
# имя файла с этими частями не прогоняем (WPT-серверные фичи, ручные и рефтесты/многопроцессные тесты)
EXCLUDE_NAME = [(".sub.", "sub: серверная подстановка"), (".https.", "https: нужен https"),
                (".h2.", "h2: нужен HTTP/2"), (".manual.", "ручной"), ("-manual.", "ручной")]
META_RE = re.compile(r"^\s*//\s*META:\s*([a-z-]+)=(.*?)\s*$")
CHECKED_HELPERS = [("resources/testharness.js", os.path.join(TREE, "resources", "testharness.js")),
                   ("resources/testharnessreport.js", os.path.join(OVERLAY, "resources", "testharnessreport.js"))]


def read_pins():
    sha, dirs = None, []
    for line in open(os.path.join(HERE, "wpt_dirs.txt"), encoding="utf-8"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("sha "):
            sha = line[4:].strip()
        else:
            dirs.append(line.strip("/"))
    return sha, dirs


def read_meta(path):
    meta = {"script": [], "global": None, "variant": []}
    with open(path, encoding="utf-8", errors="replace") as f:
        for i, line in enumerate(f):
            if i > 300:
                break
            m = META_RE.match(line)
            if m:
                k, v = m.groups()
                if k == "script":
                    meta["script"].append(v)
                elif k == "global":
                    meta["global"] = v
                elif k == "variant":
                    meta["variant"].append(v)
            elif line.strip() and not line.lstrip().startswith(("//", "/*", "*")):
                break
    return meta


def discover(dirs):
    """Список тестов: ключ = путь от корня WPT (x.any.js для any-тестов), плюс причины исключения."""
    tests, excluded = {}, collections.Counter()
    for d in dirs:
        base = os.path.join(TREE, d)
        for root, subdirs, files in os.walk(base):
            rel_root = os.path.relpath(root, TREE)
            if set(rel_root.split(os.sep)) & HELPER_DIRS:
                continue
            for name in files:
                rel = posixpath.join(rel_root.replace(os.sep, "/"), name)
                if name.endswith(".any.js"):
                    kind = "any"
                elif name.endswith(".html"):
                    kind = "html"
                else:
                    continue
                why = next((r for part, r in EXCLUDE_NAME if part in name), None)
                if why:
                    excluded[why] += 1
                    continue
                if kind == "html":
                    with open(os.path.join(root, name), encoding="utf-8", errors="replace") as f:
                        txt = f.read()
                    if "testharness.js" not in txt:
                        excluded["html без testharness.js (рефтест или другое)"] += 1
                        continue
                tests[rel] = kind
    return tests, excluded


def any_variants(rel_js):
    """Для .any.js: список (адрес страницы, пометка global window есть). Варианты — отдельные страницы."""
    meta = read_meta(os.path.join(TREE, rel_js))
    if meta["global"] is not None and "window" not in [g.strip() for g in meta["global"].split(",")]:
        return None, meta
    variants = meta["variant"] or [""]
    out = []
    for v in variants:
        q = v if v.startswith("?") or not v else "?" + v
        out.append(q)
    return out, meta


def any_html(rel_js, meta):
    d = posixpath.dirname("/" + rel_js)
    scripts = ["/resources/testharness.js", "/resources/testharnessreport.js"]
    for s in meta["script"]:
        scripts.append(s if s.startswith("/") else posixpath.normpath(posixpath.join(d, s)))
    body = "<!doctype html><meta charset=utf-8>\n"
    body += "".join('<script src="%s"></script>\n' % s for s in scripts)
    body += '<script src="/%s"></script>\n' % rel_js
    return body.encode("utf-8")


TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8",
         ".json": "application/json", ".css": "text/css; charset=utf-8", ".txt": "text/plain; charset=utf-8"}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"

    def log_message(self, *a):
        pass

    def do_GET(self):
        path = urllib.parse.unquote(urllib.parse.urlsplit(self.path).path)
        rel = path.lstrip("/")
        body, fpath = None, None
        if rel == "resources/testharnessreport.js":
            fpath = os.path.join(OVERLAY, rel)
        elif rel.endswith(".any.html"):
            js = rel[: -len(".html")] + ".js"
            if os.path.isfile(os.path.join(TREE, js)):
                body = any_html(js, read_meta(os.path.join(TREE, js)))
        else:
            fpath = os.path.join(TREE, rel)
        if body is None:
            real = os.path.realpath(fpath) if fpath else ""
            roots = (os.path.realpath(TREE), os.path.realpath(OVERLAY))
            if not fpath or not os.path.isfile(real) or not real.startswith(roots):
                self.send_error(404)
                return
            with open(real, "rb") as f:
                body = f.read()
        ext = os.path.splitext(rel)[1]
        self.send_response(200)
        self.send_header("Content-Type", TYPES.get(ext, "application/octet-stream"))
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def run_one(port, url_path, tmo):
    url = "http://127.0.0.1:%d/%s" % (port, url_path)
    t0 = time.time()
    p = subprocess.Popen([JSVM, "--open", url, "--dom"], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         start_new_session=True)
    try:
        out, err = p.communicate(timeout=tmo)
        kind = "ok"
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        out, err = p.communicate()
        kind = "timeout"
    ms = int((time.time() - t0) * 1000)
    text = (out + err).decode("utf-8", "replace")
    for line in text.split("\n"):  # не splitlines: JSON может содержать U+2028, он там разделителем не считается
        if line.startswith("WPT_RESULT "):
            try:
                r = json.loads(line[len("WPT_RESULT "):])
            except ValueError:
                break
            # итог напечатан до обрыва по таймауту: результат настоящий, но процесс дольше TMO
            return {"k": "ok", "h": r["h"], "m": r.get("m", ""), "t": r["t"], "ms": ms, "late": kind == "timeout"}
    if kind != "timeout":
        kind = "crash" if p.returncode < 0 else "nores"
    tail = [l[:200] for l in text.splitlines() if l.strip()][-2:]
    return {"k": kind, "rc": p.returncode, "tail": tail, "ms": ms}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list")
    ap.add_argument("--only", action="append", default=[])
    ap.add_argument("--out", default=os.path.join(RESULTS, "last.json"))
    ap.add_argument("--gate", action="store_true")
    a = ap.parse_args()

    sha, dirs = read_pins()
    stamp = os.path.join(TREE, ".sha")
    if not os.path.isfile(stamp):
        sys.exit("нет tree/: сначала jspack/tests/wpt/fetch.sh")
    have = open(stamp).read().strip()
    if have != sha:
        sys.exit("tree/ на коммите %s, а в wpt_dirs.txt закреплён %s: переписать fetch.sh" % (have, sha))
    if not os.path.isfile(JSVM):
        sys.exit("нет бинарника jsvm: задайте JSVM=путь/к/jsvm")

    found, excluded = discover(dirs)
    wanted = None
    if a.list:
        wanted = set()
        for line in open(a.list, encoding="utf-8"):
            line = line.strip()
            if line and not line.startswith("#"):
                wanted.add(line[:-len(".html")] + ".js" if line.endswith(".any.html") else line)
        missing = sorted(w for w in wanted if w not in found)
        if missing:
            print("в срезе нет %d из списка, например: %s" % (len(missing), missing[:3]), file=sys.stderr)
        wanted &= set(found)
    jobs = []  # (ключ, адрес страницы, пометка)
    skipped = {}
    for rel in sorted(found):
        if wanted is not None and rel not in wanted:
            continue
        if a.only and not any(rel.startswith(p) for p in a.only):
            continue
        if found[rel] == "html":
            jobs.append((rel, rel, ""))
            continue
        queries, meta = any_variants(rel)
        if queries is None:
            skipped[rel] = "global без window"
            continue
        for q in queries:
            key = rel + q
            jobs.append((key, rel[:-3] + ".html" + q, ""))

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    tmo = float(os.environ.get("TMO", "60"))
    nj = int(os.environ.get("JOBS", "4"))
    print("тестов к прогону: %d (исключено по имени и типу: %d, пропущено: %d); jsvm: %s; параллельно %d"
          % (len(jobs), sum(excluded.values()), len(skipped), JSVM, nj), file=sys.stderr)
    done = [0]
    lock = threading.Lock()
    results = {}

    def job(item):
        key, url_path, _ = item
        r = run_one(server.server_port, url_path, tmo)
        with lock:
            results[key] = r
            done[0] += 1
            if done[0] % 200 == 0:
                print("прогнано %d/%d" % (done[0], len(jobs)), file=sys.stderr)

    with ThreadPoolExecutor(nj) as ex:
        list(ex.map(job, jobs))
    server.shutdown()

    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    data = {
        "sha": sha,
        "jsvm": os.path.basename(JSVM),
        "time": time.strftime("%Y-%m-%d %H:%M:%S"),
        "excluded": dict(excluded),
        "skipped": skipped,
        "harness": {name: sha256(path) for name, path in CHECKED_HELPERS if os.path.isfile(path)},
        "tests": dict(sorted(results.items())),
    }
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)
    agg = [sys.executable, "-I", os.path.join(HERE, "agg.py"), a.out]
    base = os.path.join(HERE, "baseline.json")
    if a.gate:
        agg += ["--baseline", base]
    sys.exit(subprocess.call(agg))


if __name__ == "__main__":
    main()
