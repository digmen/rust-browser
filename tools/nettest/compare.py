#!/usr/bin/env python3
"""Сравнение сети нашего браузера с Chrome на сценариях стенда (tools/nettest/srv.py). Python 3, без зависимостей.

  python3 tools/nettest/compare.py --art <папка сборки с layout/target/release/browser и jspack/target/release/jsvm>
                                   [--only a,b] [--chrome-json chrome.json] [--out-dir DIR] [--timeout 60]
                                   [--write-readme tools/nettest/README.md] [--base http://127.0.0.1:порт]

Что делает: поднимает srv.py (или берёт --base), снимает Chrome через chrome_net.mjs (или читает --chrome-json),
затем для каждого сценария запускает наш браузер `browser --test <адрес> --report-json …` (свой HOME, чтобы дисковый
кэш и куки были пустыми; зависание режется по --timeout и записывается как найденное), забирает журнал сервера
и сверяет:
  запросы   набор (метод, путь, статус) из журнала сервера: что пришло от клиента и что сервер ответил
  итог      объект «RESULT {…}» из document.title (что увидела сама страница: куки, статусы, тексты, размеры)
  адрес     адрес страницы после переходов
  заголовки имена заголовков запроса по каждому (метод, путь): чего нет у нас, что лишнее у нас (на «совпало» не влияет)
  соединения число разных клиентских соединений (keep-alive)
«Совпало» = запросы, итог и адрес равны и наш браузер не завис и не упал. Различия — не ошибка сравнителя, а находки.
"""
import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request
from collections import Counter

HERE = os.path.dirname(os.path.abspath(__file__))
IGNORE_PATHS = ("/favicon.ico",)
START, END = "<!-- TABLE:START -->", "<!-- TABLE:END -->"


def http_json(url):
    with urllib.request.urlopen(url, timeout=30) as r:
        return json.loads(r.read())


def start_server():
    p = subprocess.Popen([sys.executable, os.path.join(HERE, "srv.py"), "--port", "0"], stdout=subprocess.PIPE, text=True)
    line = p.stdout.readline().strip()
    if not line.startswith("PORT "):
        p.kill()
        raise SystemExit("srv.py не сообщил порт: %r" % line)
    return p, "http://127.0.0.1:%s" % line.split()[1]


# ---------------------------------------------------------------- наш браузер

FONTS_REL = os.path.join("Library", "Caches", "rust-browser", "fonts")
FONT_SEED = {"dir": os.path.join(os.path.expanduser("~"), FONTS_REL)}


def seed_fonts(home):
    """Наш браузер без --fonts bundled скачивает Roboto с fonts.googleapis.com в кэш HOME. Чтобы не ходить в интернет
    на каждом сценарии, кладём уже скачанные шрифты в свежий HOME (копия; настоящий HOME не меняется)."""
    src = FONT_SEED["dir"]
    if os.path.isdir(src):
        shutil.copytree(src, os.path.join(home, FONTS_REL))


def remember_fonts(home):
    got = os.path.join(home, FONTS_REL)
    if not os.path.isdir(FONT_SEED["dir"]) and os.path.isdir(got):
        keep = tempfile.mkdtemp(prefix="nettest-fonts-")
        shutil.copytree(got, keep, dirs_exist_ok=True)
        FONT_SEED["dir"] = keep


def run_ours(art, base, name, out_dir, timeout):
    browser = os.path.join(art, "layout/target/release/browser")
    jsvm = os.path.join(art, "jspack/target/release/jsvm")
    http_json(base + "/__reset")
    home = tempfile.mkdtemp(prefix="nettest-home-")
    seed_fonts(home)
    rep = os.path.join(out_dir, "ours-%s.json" % name)
    if os.path.exists(rep):
        os.remove(rep)
    env = dict(os.environ, HOME=home, NET_LOG="1", RB_JSVM=jsvm)
    cmd = [browser, "--test", "%s/s/%s" % (base, name), "--report-json", rep]
    t0 = time.time()
    log_path = os.path.join(out_dir, "ours-%s.log" % name)
    status = "ok"
    code = None
    with open(log_path, "wb") as lf:
        p = subprocess.Popen(cmd, stdout=lf, stderr=subprocess.STDOUT, env=env, start_new_session=True)
        try:
            code = p.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            status = "hang"
            os.killpg(p.pid, signal.SIGKILL)
            p.wait()
    elapsed = round((time.time() - t0) * 1000)
    if status == "ok" and code != 0:
        status = "crash(%s)" % (("сигнал %d" % -code) if code < 0 else "код %d" % code)
    report = None
    if os.path.exists(rep):
        try:
            report = json.load(open(rep, encoding="utf-8"))
        except Exception:
            report = None
    remember_fonts(home)
    shutil.rmtree(home, ignore_errors=True)
    slog = http_json(base + "/__log")
    text = open(log_path, "rb").read().decode("utf-8", "replace")
    return {
        "status": status, "elapsed_ms": elapsed, "report": report, "server_log": slog["entries"], "counters": slog["counters"],
        "net_retries": sum(1 for l in text.splitlines() if "повтор" in l and l.startswith("СЕТЬ")),
        "log_tail": text[-600:],
    }


# ---------------------------------------------------------------- нормализация и сравнение

def norm_entries(entries):
    return [e for e in entries if not e["path"].startswith("/__") and e["path"] not in IGNORE_PATHS]


def req_multiset(entries):
    return Counter((e["method"], e["path"], e["status"]) for e in norm_entries(entries))


def header_names(e):
    return {k.lower() for k, _ in e["req_headers"]}


def header_diffs(c_entries, o_entries):
    """По каждому (метод, путь), который есть у обоих: имена заголовков, которых нет у нас / лишние у нас."""
    first = lambda es: {(e["method"], e["path"]): e for e in reversed(norm_entries(es))}
    c, o = first(c_entries), first(o_entries)
    miss, extra = {}, {}
    for key in c:
        if key in o:
            m = sorted(header_names(c[key]) - header_names(o[key]))
            x = sorted(header_names(o[key]) - header_names(c[key]))
            if m:
                miss["%s %s" % key] = m
            if x:
                extra["%s %s" % key] = x
    return miss, extra


def parse_result(title):
    """«RESULT {…}» — все тесты страницы прошли, «PARTIAL {…}» — остановились на первом непройденном."""
    if title and (title.startswith("RESULT ") or title.startswith("PARTIAL ")):
        try:
            return json.loads(title.split(" ", 1)[1])
        except Exception:
            return {"_bad_json": title[:200]}
    return None


def short(v, n=60):
    s = json.dumps(v, ensure_ascii=False, sort_keys=True) if not isinstance(v, str) else v
    return s if len(s) <= n else s[:n - 1] + "…"


def result_diffs(cr, orr):
    if cr is None and orr is None:
        return []
    if cr is None or orr is None:
        return ["итог страницы: Chrome %s, у нас %s" % ("есть" if cr is not None else "нет", "есть" if orr is not None else "нет")]
    out = []
    for k in sorted(set(cr) | set(orr)):
        if cr.get(k, "<нет>") != orr.get(k, "<нет>"):
            out.append("%s: Chrome=%s, мы=%s" % (k, short(cr.get(k, "<нет>")), short(orr.get(k, "<нет>"))))
    return out


def compare_one(name, ch, ours):
    reasons, details = [], []
    c_entries = ch["server_log"] if ch else []
    o_entries = ours["server_log"]
    if ours["status"] != "ok":
        reasons.append(ours["status"].upper() if ours["status"] == "hang" else "СБОЙ")
        details.append("наш браузер: %s; хвост вывода: %s" % (ours["status"], ours["log_tail"].replace("\n", " | ")[-300:]))
    if ch:
        cm, om = req_multiset(c_entries), req_multiset(o_entries)
        if cm != om:
            reasons.append("запросы")
            only_c = cm - om
            only_o = om - cm
            for (m, p, s), n in sorted(only_c.items()):
                details.append("только у Chrome: %s %s → %s (×%d)" % (m, p, s, n))
            for (m, p, s), n in sorted(only_o.items()):
                details.append("только у нас: %s %s → %s (×%d)" % (m, p, s, n))
    ctitle = ch["title"] if ch else None
    otitle = (ours["report"] or {}).get("title")
    cr, orr = parse_result(ctitle), parse_result(otitle)
    if ch:
        d = result_diffs(cr, orr)
        if d:
            reasons.append("итог")
            details += ["итог: " + x for x in d]
        elif cr is None and orr is None and ctitle != otitle:
            reasons.append("заголовок")
            details.append("заголовок: Chrome=%s, мы=%s" % (short(ctitle or ""), short(otitle or "")))
        curl = ch.get("final_url")
        ourl = (ours["report"] or {}).get("url_final")
        if curl and ourl and curl != ourl:
            reasons.append("адрес")
            details.append("адрес после переходов: Chrome=%s, мы=%s" % (curl, ourl))
    miss, extra = header_diffs(c_entries, o_entries) if ch else ({}, {})
    return {
        "ok": not reasons, "reasons": reasons, "details": details, "hdr_missing": miss, "hdr_extra": extra,
        "chrome": summarize(ch, "chrome") if ch else None, "ours": summarize(ours, "ours"),
    }


def summarize(x, who):
    es = norm_entries(x["server_log"])
    conns = len({e["conn"] for e in es})
    # Chrome: до первого «RESULT» в заголовке; мы: load_ms отчёта (до последнего изменения сети/дерева; сам режим --test
    # держит страницу ещё ≥1,5 с ради правила «страница готова», поэтому полное время процесса не берём)
    t = x.get("elapsed_ms") if who == "chrome" else ((x["report"] or {}).get("load_ms") or x.get("elapsed_ms"))
    title = x["title"] if who == "chrome" else (x["report"] or {}).get("title")
    return {"requests": len(es), "conns": conns, "ms": t, "has_result": bool(title and title.startswith("RESULT")), "partial": bool(title and title.startswith("PARTIAL")),
            "status": "ok" if who == "chrome" else x["status"], "retries": x.get("net_retries", 0)}


# ---------------------------------------------------------------- вывод

def cell(s):
    if s is None:
        return "—"
    if s["status"] != "ok":
        return "**%s**, %d запр." % (s["status"], s["requests"])
    r = "итог есть" if s["has_result"] else ("итог неполный" if s.get("partial") else "итога нет")
    extra = ", повторов сети %d" % s["retries"] if s.get("retries") else ""
    return "%d запр., %d соед., %.1f с, %s%s" % (s["requests"], s["conns"], (s["ms"] or 0) / 1000, r, extra)


def render(cmp_res, meta):
    L = []
    L.append("Chrome: %s. Сборка нашего браузера: %s. Сценариев: %d, совпало: %d." % (
        meta["chrome"], meta["art"], len(cmp_res), sum(1 for r in cmp_res.values() if r["ok"])))
    L.append("")
    L.append("| сценарий | Chrome | мы | совпало |")
    L.append("|---|---|---|---|")
    for n, r in cmp_res.items():
        hdr = ""
        if r["hdr_missing"]:
            hdr = "; нет заголовков: %d путей" % len(r["hdr_missing"])
        L.append("| %s | %s | %s | %s |" % (n, cell(r["chrome"]), cell(r["ours"]),
                                           "да" + hdr if r["ok"] else "**нет**: " + ", ".join(r["reasons"]) + hdr))
    L.append("")
    L.append("Различия по сценариям:")
    L.append("")
    for n, r in cmp_res.items():
        if r["details"]:
            L.append("- **%s**" % n)
            for d in r["details"][:10]:
                L.append("  - %s" % d.replace("|", "/"))
            if len(r["details"]) > 10:
                L.append("  - … ещё %d" % (len(r["details"]) - 10))
    # сводка по заголовкам
    miss, extra = Counter(), Counter()
    for r in cmp_res.values():
        for key, names in r["hdr_missing"].items():
            for h in names:
                miss[h] += 1
        for key, names in r["hdr_extra"].items():
            for h in names:
                extra[h] += 1
    L.append("")
    L.append("Заголовки запросов, которых нет у нас, хотя Chrome шлёт (сколько пар «метод путь» по всем сценариям): " +
             (", ".join("`%s` ×%d" % (h, n) for h, n in miss.most_common()) or "нет"))
    L.append("")
    L.append("Лишние у нас (Chrome не шлёт): " + (", ".join("`%s` ×%d" % (h, n) for h, n in extra.most_common()) or "нет"))
    return "\n".join(L)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--art", default=os.environ.get("NETTEST_ART"), help="папка сборки (layout/target/release/browser); или переменная NETTEST_ART")
    ap.add_argument("--only", default="")
    ap.add_argument("--chrome-json")
    ap.add_argument("--no-chrome", action="store_true", help="только наш браузер")
    ap.add_argument("--out-dir")
    ap.add_argument("--timeout", type=int, default=60)
    ap.add_argument("--base")
    ap.add_argument("--write-readme")
    a = ap.parse_args()
    if not a.art:
        raise SystemExit("укажите --art <папка сборки> или переменную NETTEST_ART")
    out_dir = a.out_dir or tempfile.mkdtemp(prefix="nettest-out-")
    os.makedirs(out_dir, exist_ok=True)
    srv = None
    base = a.base
    if not base:
        srv, base = start_server()
    try:
        only = [x for x in a.only.split(",") if x]
        names = [s["name"] for s in http_json(base + "/__scenarios")["scenarios"] if not only or s["name"] in only]
        chrome = None
        if a.chrome_json:
            chrome = json.load(open(a.chrome_json, encoding="utf-8"))
        elif not a.no_chrome:
            cj = os.path.join(out_dir, "chrome.json")
            cmd = ["node", os.path.join(HERE, "chrome_net.mjs"), "--base", base, "--out", cj]
            if only:
                cmd += ["--only", ",".join(only)]
            subprocess.run(cmd, check=True)
            chrome = json.load(open(cj, encoding="utf-8"))
        res = {}
        for n in names:
            ours = run_ours(a.art, base, n, out_dir, a.timeout)
            ch = chrome["scenarios"].get(n) if chrome else None
            res[n] = compare_one(n, ch, ours)
            r = res[n]
            print("%-24s %s %s" % (n, "OK " if r["ok"] else "НЕТ", ",".join(r["reasons"])), file=sys.stderr, flush=True)
        meta = {"chrome": chrome["chrome"] if chrome else "не снимался", "art": os.path.basename(a.art.rstrip("/"))}
        table = render(res, meta)
        json.dump({"meta": meta, "results": res}, open(os.path.join(out_dir, "results.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
        print(table)
        if a.write_readme:
            s = open(a.write_readme, encoding="utf-8").read()
            if START not in s or END not in s:
                raise SystemExit("в README нет маркеров %s … %s" % (START, END))
            s = re.sub(re.escape(START) + ".*?" + re.escape(END), lambda m: START + "\n" + table + "\n" + END, s, flags=re.S)
            open(a.write_readme, "w", encoding="utf-8").write(s)
        print("результаты и журналы: " + out_dir, file=sys.stderr)
    finally:
        if srv:
            srv.kill()


if __name__ == "__main__":
    main()
