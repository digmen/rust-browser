#!/usr/bin/env python3
# Сравнение test262: Boa (шарды run.py с оболочкой boa-wrap.sh) против нашего движка jsvm (список прошедших в jspack/tests/t262/baseline/*.txt).
# Линейка одна: тот же run.py, тот же закреплённый test262, те же пропуски по features. Модули ES не считаем (отдельный прогон).
import sys, glob, os, collections
res_dir, base_dir = sys.argv[1], sys.argv[2]
boa = {}
for f in sorted(glob.glob(os.path.join(res_dir, '*.tsv'))):
    for l in open(f, encoding='utf-8'):
        p = l.rstrip('\n').split('\t')
        if len(p) == 2: boa[p[0]] = p[1]
jsvm = set()
for g in ('language', 'built-ins', 'annexB', 'intl402'):
    jsvm |= {l.strip() for l in open(os.path.join(base_dir, g + '.txt'), encoding='utf-8') if l.strip()}
grp = lambda p: p.split('/')[0]
rows = collections.defaultdict(lambda: collections.Counter())
for p, st in boa.items():
    g = grp(p)
    if st == 'SKIP': rows[g]['skip'] += 1; continue
    rows[g]['ran'] += 1
    b = st == 'PASS'; j = p in jsvm
    rows[g]['boa'] += b; rows[g]['jsvm'] += j; rows[g]['both'] += b and j
    rows[g]['only_boa'] += b and not j; rows[g]['only_jsvm'] += j and not b
    rows[g][st] += 1
tot = collections.Counter()
for g in rows: tot.update(rows[g])
out = ['| группа | прогнано | Boa прошло | jsvm прошло | оба | только Boa | только jsvm | Boa: падений/таймаутов/паник |', '|---|---|---|---|---|---|---|---|']
for g in sorted(rows) + ['ВСЕГО']:
    c = tot if g == 'ВСЕГО' else rows[g]
    out.append('| %s | %d | %d (%.1f%%) | %d (%.1f%%) | %d | %d | %d | %d / %d / %d |' % (g, c['ran'], c['boa'], 100 * c['boa'] / max(1, c['ran']), c['jsvm'], 100 * c['jsvm'] / max(1, c['ran']), c['both'], c['only_boa'], c['only_jsvm'], c['FAIL'], c['TIMEOUT'], c['PANIC']))
print('\n'.join(out))
