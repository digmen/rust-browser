#!/usr/bin/env python3
"""Ночные замеры: берёт вывод трёх прогонов, дописывает строку в историю и печатает график.
Использование: metrics.py ENGINE.txt T262.txt MEM.txt PREV_DIR OUT_DIR
История лежит в metrics.json (артефакт metrics-history; прошлую версию скачивает workflow)."""
import json, os, re, sys, datetime

eng, t262, mem, prev_dir, out_dir = sys.argv[1:6]
rd = lambda p: open(p, encoding='utf-8', errors='replace').read() if os.path.exists(p) else ''

row = {'date': datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%d %H:%M'),
       'sha': os.environ.get('GITHUB_SHA', '')[:7], 'ref': os.environ.get('GITHUB_REF_NAME', '')}
m = re.search(r'полностью: (\d+) из (\d+); строк эталона совпало: (\d+) из (\d+)', rd(eng))
if m: row.update(eng_full=int(m[1]), eng_total=int(m[2]), eng_lines=int(m[3]), eng_lines_total=int(m[4]))
m = re.search(r'ИТОГО (\d+) / (\d+)', rd(t262))
if m: row.update(t262_pass=int(m[1]), t262_total=int(m[2]))
memrows = {}
for l in rd(mem).splitlines():
    c = [x.strip() for x in l.strip().strip('|').split('|')]
    if len(c) >= 5 and c[0] and not c[0].startswith(('программа', '---')):
        def num(s):
            s = s.split()[0] if s else ''
            return int(s) if s.isdigit() else None
        memrows[c[0]] = {'rss': num(c[1]), 'peak': num(c[2]), 'live': num(c[3]), 'foot': num(c[4])}
row['mem'] = memrows

hist = []
p = os.path.join(prev_dir, 'metrics.json')
if os.path.exists(p):
    try: hist = json.load(open(p, encoding='utf-8'))
    except Exception: hist = []
hist.append(row)
hist = hist[-120:]
os.makedirs(out_dir, exist_ok=True)
json.dump(hist, open(os.path.join(out_dir, 'metrics.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)

def pct(a, b): return round(100.0 * a / b, 1) if a is not None and b else None
out = ['## Замеры движка', '']
last = hist[-14:]
out += ['| дата | коммит | тесты движка | строки эталона | test262 | RSS страницы 5 МБ, МБ |', '|---|---|---|---|---|---|']
for r in last:
    t = f"{r['t262_pass']}/{r['t262_total']} ({pct(r['t262_pass'], r['t262_total'])}%)" if 't262_total' in r else '—'
    e = f"{r['eng_full']}/{r['eng_total']}" if 'eng_total' in r else '—'
    ln = f"{r['eng_lines']}/{r['eng_lines_total']}" if 'eng_lines_total' in r else '—'
    big = (r.get('mem', {}).get('pg_big5mb_callall') or {}).get('rss')
    out.append(f"| {r['date']} | {r['sha']} | {e} | {ln} | {t} | {big if big is not None else '—'} |")

def chart(title, ylabel, key, lo, hi):
    pts = [(r['date'][5:10], key(r)) for r in last if key(r) is not None]
    if len(pts) < 2: return []
    xs = ', '.join('"%s"' % d for d, _ in pts); ys = ', '.join(str(v) for _, v in pts)
    return ['', '```mermaid', 'xychart-beta', f'    title "{title}"', f'    x-axis [{xs}]',
            f'    y-axis "{ylabel}" {lo} --> {hi}', f'    line [{ys}]', '```']
out += chart('Доля test262, %', '%', lambda r: pct(r.get('t262_pass'), r.get('t262_total')), 0, 100)
out += chart('Тесты движка пройдены полностью, %', '%', lambda r: pct(r.get('eng_full'), r.get('eng_total')), 0, 100)
vals = [(r.get('mem', {}).get('pg_big5mb_callall') or {}).get('rss') for r in last]
vals = [v for v in vals if v]
if vals:
    out += chart('Память: страница со скриптом 5 МБ (RSS, МБ)', 'МБ',
                 lambda r: (r.get('mem', {}).get('pg_big5mb_callall') or {}).get('rss'), 0, max(vals) + 50)
txt = '\n'.join(out) + '\n'
open(os.path.join(out_dir, 'summary.md'), 'w', encoding='utf-8').write(txt)
print(txt)
