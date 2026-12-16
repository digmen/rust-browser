#!/usr/bin/env python3
"""Сводка результатов run.py: по разделам — файлы целиком, подтесты, причины падения.

  agg.py results/last.json                         печать сводки
  agg.py results/last.json --baseline baseline.json  то же + ворота: падение раздела > 0.5 п.п. = код 1,
                                                     другой коммит WPT или изменённые помощники = код 2
  agg.py results/last.json --write-baseline baseline.json  записать базу из этого прогона (отдельным коммитом)

«Целиком» = файл дал результат, харнесс без ошибки и все подтесты PASS. Подтесты считаются только по файлам с
результатом; файлы без результата (нет вывода, таймаут, падение) идут в знаменатель «файлов» и в отдельный счёт.
"""
import argparse, collections, json, re, sys

STATUS = {0: "PASS", 1: "FAIL", 2: "TIMEOUT", 3: "NOTRUN", 4: "PRECOND"}
TOL = 0.5  # п.п.


def section(path):
    parts = path.split("/")
    if parts[0] in ("dom", "html") and len(parts) > 2:
        return "/".join(parts[:2])
    return parts[0]


STATS = ("страница", "  перевод", "  ")


def cause_line(tail):
    """Последняя строка вывода, которая не статистика jsvm (статистика — «страница: …», «  перевод по шагам»)."""
    for line in reversed(tail or []):
        if line.strip() and not line.startswith(STATS):
            return line
    return None


def norm(msg):
    msg = (msg or "").strip()
    line = msg.splitlines()[0] if msg else "(без сообщения)"
    line = re.sub(r"0x[0-9a-fA-F]+", "0xN", line)
    line = re.sub(r'"[^"]*"', '"…"', line)
    line = re.sub(r"'[^']*'", "'…'", line)
    line = re.sub(r"\d+(\.\d+)?", "N", line)
    return line[:120]


def summarize(data):
    secs = collections.defaultdict(lambda: collections.Counter())
    sub_reason = collections.Counter()
    sub_where = collections.defaultdict(collections.Counter)
    file_reason = collections.Counter()
    for path, r in data["tests"].items():
        s = secs[section(path)]
        s["files"] += 1
        if r["k"] != "ok":
            s["noresult"] += 1
            if r["k"] == "timeout":
                file_reason["таймаут (TMO)"] += 1
            elif r["k"] == "crash":
                file_reason["падение процесса jsvm"] += 1
            else:
                line = cause_line(r.get("tail"))
                file_reason["нет WPT_RESULT: " + (norm(line) if line else "харнесс не завершился, в выводе пусто")] += 1
            continue
        subs = r["t"]
        s["sub_total"] += len(subs)
        s["sub_pass"] += sum(1 for t in subs if t[1] == 0)
        if r["h"] != 0:
            s["harness_bad"] += 1
            file_reason["харнесс: %s: %s" % (STATUS.get(r["h"], r["h"]), norm(r.get("m")))] += 1
        elif subs and all(t[1] == 0 for t in subs):
            s["whole"] += 1
        for t in subs:
            if t[1] != 0:
                key = "%s: %s" % (STATUS.get(t[1], t[1]), norm(t[2]))
                sub_reason[key] += 1
                sub_where[key][section(path)] += 1
    return secs, sub_reason, file_reason, sub_where


def pct(a, b):
    return 100.0 * a / b if b else 0.0


def print_report(data, secs, sub_reason, file_reason, sub_where):
    print("коммит WPT %s, прогон %s, jsvm %s" % (data["sha"], data.get("time", "?"), data.get("jsvm", "?")))
    print("%-30s %6s %14s %16s %9s %8s" % ("раздел", "файлов", "целиком", "подтесты", "нет рез.", "харнесс"))
    tot = collections.Counter()
    for name in sorted(secs):
        s = secs[name]
        print("%-30s %6d %6d (%5.1f%%) %6d/%-6d (%5.1f%%) %9d %8d" % (
            name, s["files"], s["whole"], pct(s["whole"], s["files"]), s["sub_pass"], s["sub_total"],
            pct(s["sub_pass"], s["sub_total"]), s["noresult"], s["harness_bad"]))
        tot.update(s)
    print("%-30s %6d %6d (%5.1f%%) %6d/%-6d (%5.1f%%) %9d %8d" % (
        "ИТОГО", tot["files"], tot["whole"], pct(tot["whole"], tot["files"]), tot["sub_pass"], tot["sub_total"],
        pct(tot["sub_pass"], tot["sub_total"]), tot["noresult"], tot["harness_bad"]))
    print("исключено по имени/типу: %s" % (data.get("excluded") or {}))
    print("пропущено (global без window и т.п.): %d" % len(data.get("skipped") or {}))
    print("\nтоп-10 причин падения подтестов (штук):")
    for k, v in sub_reason.most_common(10):
        where = sub_where[k].most_common(1)[0][0]
        print("  %6d  %s   [чаще в: %s]" % (v, k, where))
    print("\nтоп-10 причин по файлам (нет результата, харнесс):")
    for k, v in file_reason.most_common(10):
        print("  %6d  %s" % (v, k))


def gate(data, base):
    bad = []
    if base["sha"] != data["sha"]:
        print("ворота: коммит WPT %s, в базе %s: пересчитать базу отдельным коммитом" % (data["sha"], base["sha"]))
        return 2
    if base.get("harness") != data.get("harness"):
        print("ворота: помощники WPT или наш overlay изменились (хэши не совпадают с базой)")
        return 2
    secs = summarize(data)[0]
    red = 0
    for name, b in sorted(base["sections"].items()):
        if name not in secs:
            print("КРАСНЫЙ %s: раздела нет в прогоне" % name)
            red += 1
            continue
        s = secs[name]
        now_sub = pct(s["sub_pass"], s["sub_total"])
        now_whole = pct(s["whole"], s["files"])
        drop_sub = b["sub_pct"] - now_sub
        drop_whole = b["whole_pct"] - now_whole
        if drop_sub > TOL or drop_whole > TOL:
            print("КРАСНЫЙ %s: подтесты %.2f%% (было %.2f%%), целиком %.2f%% (было %.2f%%)" % (
                name, now_sub, b["sub_pct"], now_whole, b["whole_pct"]))
            red += 1
    for name in sorted(set(secs) - set(base["sections"])):
        print("новый раздел без базы: %s (внести в базу отдельным коммитом)" % name)
    print("ворота: %s" % ("красные разделы: %d" % red if red else "зелёные, падений больше 0.5 п.п. нет"))
    return 1 if red else 0


def write_baseline(data, path):
    secs = summarize(data)[0]
    out = {
        "_about": "База прогона run.py на коммите WPT из wpt_dirs.txt. Проценты: sub_pct по подтестам, whole_pct по файлам целиком. Ворота: падение > 0.5 п.п. по разделу = красный. Пересчитывать отдельным коммитом.",
        "sha": data["sha"],
        "jsvm": data.get("jsvm"),
        "time": data.get("time"),
        "harness": data.get("harness"),
        "sections": {},
    }
    for name in sorted(secs):
        s = secs[name]
        out["sections"][name] = {"files": s["files"], "whole_pct": round(pct(s["whole"], s["files"]), 2),
                                 "sub_pct": round(pct(s["sub_pass"], s["sub_total"]), 2)}
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
        f.write("\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results")
    ap.add_argument("--baseline")
    ap.add_argument("--write-baseline")
    a = ap.parse_args()
    data = json.load(open(a.results, encoding="utf-8"))
    if a.write_baseline:
        write_baseline(data, a.write_baseline)
        print("база записана: %s" % a.write_baseline)
        return 0
    secs, sub_reason, file_reason, sub_where = summarize(data)
    print_report(data, secs, sub_reason, file_reason, sub_where)
    if a.baseline:
        base = json.load(open(a.baseline, encoding="utf-8"))
        return gate(data, base)
    return 0


if __name__ == "__main__":
    sys.exit(main())
