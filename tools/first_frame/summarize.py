#!/usr/bin/env python3
"""Разбор серии прогонов run_many.sh: по каждому прогону — время первого кадра, разбивка по фазам движка
(компиляция скриптов, их выполнение, ожидание сети, прочее) и самые длинные паузы между событиями прогресса.
Читает только числа из out.txt («ход N мс: стадия a b»), report.json и meta.json; содержимое страницы не выводит.
usage: python3 -I summarize.py <папка-серии>"""
import json
import re
import sys
import pathlib

LINE = re.compile(r"^\s*ход (\d+) мс: (\w+) (\d+) (\d+)")
FRAME = re.compile(r"страница за ([\d.]+) с")


def parse_run(d):
    ev = []
    out = (d / "out.txt").read_text(errors="replace") if (d / "out.txt").exists() else ""
    for line in out.splitlines():
        m = LINE.match(line)
        if m:
            ev.append((int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4))))
    fm = FRAME.search(out)
    res = {"frame_line_s": float(fm.group(1)) if fm else None, "events": len(ev)}
    try:
        rep = json.loads((d / "report.json").read_text())
        res["first_frame_ms"] = rep.get("first_frame_ms")
        res["load_ms"] = rep.get("load_ms")
        res["ready"] = rep.get("net", {}).get("ready")
    except (OSError, ValueError):
        res["first_frame_ms"] = None
    try:
        meta = json.loads((d / "meta.json").read_text())
        res["rc"] = meta["rc"]
        res["load_before"] = meta["load_before"]
    except (OSError, ValueError):
        pass
    # процессорное время движка (последний отсчёт cpu.txt, формат ps «[ММ:]СС.сс» или «Ч:ММ:СС.сс»)
    try:
        last = [x for x in (d / "cpu.txt").read_text().split("\n") if x.strip()][-1].strip()
        total = 0.0
        for part in last.split(":"):
            total = total * 60 + float(part)
        res["jsvm_cpu_s"] = round(total, 2)
    except (OSError, ValueError, IndexError):
        res["jsvm_cpu_s"] = None
    # фазы: compile → run даёт длительность компиляции одного скрипта; run → следующее событие = прочее
    comp = run = other = 0
    gaps = []
    prev = None
    for cur in ev:
        if prev is not None:
            gap = cur[0] - prev[0]
            if prev[1] == "compile" and cur[1] == "run":
                comp += gap
            elif prev[1] == "run":
                run += gap
            else:
                other += gap
            gaps.append((gap, prev[1], prev[0]))
        prev = cur
    # самый большой скрипт: сколько заняла его компиляция (до события run того же скрипта)
    big = [(i, e) for i, e in enumerate(ev) if e[1] == "compile"]
    if big:
        i, e = max(big, key=lambda t: t[1][2])
        nxt = next((x for x in ev[i + 1:] if x[1] == "run"), None)
        res["largest_script_bytes"] = e[2]
        res["largest_compile_ms"] = nxt[0] - e[0] if nxt else None
    gaps.sort(reverse=True)
    last_run = max((e[0] for e in ev if e[1] == "run"), default=None)
    first_net = next((e[0] for e in ev if e[1] == "net"), None)
    frame_ms = ev[-1][0] if ev and ev[-1][1] == "frame" else None
    res.update({
        "compile_ms": comp, "run_ms_gaps": run, "other_ms": other,
        "first_net_ms": first_net, "last_script_run_ms": last_run, "frame_ms": frame_ms,
        "top_gaps": [f"{g} мс после «{s}» (в {t} мс)" for g, s, t in gaps[:3]],
    })
    return res


def main():
    root = pathlib.Path(sys.argv[1])
    rows = []
    for d in sorted(p for p in root.iterdir() if p.is_dir() and p.name.startswith("run")):
        r = parse_run(d)
        r["run"] = d.name
        rows.append(r)
    print("прогон  ff_ms  frame_s  load  rc  compile  run_gaps  other  net_from  script_end  frame_ms  события  готовность")
    for r in rows:
        print("{run:7s} {ff:>7} {fl:>7} {lb:>5} {rc:>3} {c:>8} {rg:>8} {o:>6} {n:>8} {l:>10} {f:>9} {e:>7}  {rd}".format(
            run=r["run"], ff=r.get("first_frame_ms") or "-", fl=r.get("frame_line_s") or "-",
            lb=r.get("load_before", "-"), rc=r.get("rc", "-"), c=r["compile_ms"], rg=r["run_ms_gaps"],
            o=r["other_ms"], n=r["first_net_ms"] or "-", l=r["last_script_run_ms"] or "-",
            f=r["frame_ms"] or "-", e=r["events"], rd=r.get("ready", "-")))
    print()
    for r in rows:
        print(r["run"], "; самые долгие паузы:", "; ".join(r["top_gaps"]))


if __name__ == "__main__":
    main()
