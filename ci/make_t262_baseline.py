#!/usr/bin/env python3
"""Одноразовое получение базы ПРОХОДЯЩИХ путей test262 из старых данных (инверсия).

Берёт полный список тестов в каталоге test262 (по правилам пропуска старого run.py: SKIP_FEATURES, флаг module,
_FIXTURE, нет include) и вычитает файлы *.fails старого прогона (строки «путь<TAB>причина»). Остаток = прошедшие.
Пишет jspack/tests/t262/baseline/<группа>.txt и печатает числа для ci/baseline.json.
Запуск (руками, не в CI):  python3 ci/make_t262_baseline.py <test262> <fails_normal> [<fails_normal>...] --mod <fails_mod>
Прогон CI этот файл не использует; обновление базы — только ручным коммитом.
"""
import os, re, sys, json

SKIP_FEATURES = {'Temporal', 'Atomics', 'SharedArrayBuffer', 'ShadowRealm', 'IsHTMLDDA', 'cross-realm', 'Intl.DurationFormat',
                 'Intl-enumeration', 'import-defer', 'source-phase-imports', 'FinalizationRegistry', 'WeakRef', 'host-gc-required',
                 'Atomics.waitAsync', 'immutable-arraybuffer', 'tail-call-optimization', 'json-parse-with-source'}
MOD_SKIP = {'import-bytes', 'immutable-arraybuffer'}
MODDIRS = ('language/module-code/', 'language/import/', 'language/export/')

def meta(src):
    m = re.search(r'/\*---(.*?)---\*/', src, re.S)
    d = {'includes': [], 'flags': [], 'features': []}
    if not m: return d
    y = m.group(1)
    def lst(key):
        mm = re.search(r'^%s:\s*\[(.*?)\]' % key, y, re.M | re.S)
        if mm: return [x.strip() for x in mm.group(1).split(',') if x.strip()]
        mm = re.search(r'^%s:\s*\n((?:\s+-.*\n?)+)' % key, y, re.M)
        if mm: return [x.strip()[1:].strip() for x in mm.group(1).splitlines() if x.strip()]
        return []
    d['includes'], d['flags'], d['features'] = lst('includes'), lst('flags'), lst('features')
    return d

def skipped(t262, path, modmode):
    src = open(path, encoding='utf-8', errors='replace').read(); d = meta(src); fl = d['flags']
    if SKIP_FEATURES & set(d['features']): return True
    if modmode:
        if 'module' not in fl or MOD_SKIP & set(d['features']): return True
    elif 'module' in fl: return True
    if os.path.basename(path).endswith('_FIXTURE.js'): return True
    if modmode and 'raw' in fl: return True
    if 'raw' not in fl:
        for i in d['includes']:
            if not os.path.exists(os.path.join(t262, 'harness', i)): return True
    return False

def walk(t262, rel):
    base = os.path.join(t262, 'test', rel)
    for root, ds, fs in os.walk(base):
        ds.sort()
        for f in sorted(fs):
            if f.endswith('.js'): yield os.path.join(root, f)

def fails_of(files):
    s = set()
    for fn in files:
        for l in open(fn, encoding='utf-8'):
            if l.strip(): s.add(l.split('\t')[0].strip())
    return s

def main():
    a = sys.argv[1:]
    t262 = a.pop(0)
    if '--mod' in a:
        i = a.index('--mod'); fm = a[i + 1:]; a = a[:i]
    else: fm = []
    fails = fails_of(a); mfails = fails_of(fm)
    here = os.path.dirname(os.path.abspath(__file__))
    out_dir = os.path.join(here, '..', 'jspack', 'tests', 't262', 'baseline')
    os.makedirs(out_dir, exist_ok=True)
    # (группа, каталоги, режим модулей)
    top = lambda p: sorted(d for d in os.listdir(os.path.join(t262, 'test', p)))
    groups = {
        'language': ([('language/' + d) for d in top('language') if ('language/' + d + '/') not in MODDIRS], False),
        'built-ins': (['built-ins'], False), 'annexB': (['annexB'], False), 'intl402': (['intl402'], False),
        'module': ([m.rstrip('/') for m in MODDIRS], True),
    }
    res = {}; seen_n = set(); seen_m = set()
    for g, (dirs, mod) in groups.items():
        passed, ran, skip, bad = [], 0, 0, 0
        fl = mfails if mod else fails
        seen_fail = set()
        for rel in dirs:
            for p in walk(t262, rel):
                key = os.path.relpath(p, os.path.join(t262, 'test'))
                if skipped(t262, p, mod): skip += 1; continue
                ran += 1
                if key in fl: seen_fail.add(key)
                else: passed.append(key)
        passed.sort()
        with open(os.path.join(out_dir, g + '.txt'), 'w', encoding='utf-8') as f:
            f.write('\n'.join(passed) + '\n')
        res[g] = {'pass': len(passed), 'ran': ran, 'skip': skip}
        (seen_m if mod else seen_n).update(seen_fail)
    lost = (fails - seen_n) | (mfails - seen_m)  # строки .fails, которых нет среди «запущенных» тестов — рассинхрон данных
    res['_fails_not_in_ran'] = len(lost)
    print(json.dumps(res, ensure_ascii=False, indent=1))

main()
