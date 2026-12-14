#!/usr/bin/env python3
# Прогон официального набора test262 против нашего движка jsvm. Запуск через run.sh.
# Каждый тест — отдельный процесс с таймаутом, параллельно. Режим: нестрогий, а для onlyStrict — строгий.
#
# Параметры (до списка каталогов):
#   --all          весь набор: language, built-ins, annexB, intl402 (модули ES — отдельно, --mod; staging — только явным каталогом)
#   --mod          модули ES (language/module-code, import, export), свой счёт
#   --shard i/n    только тесты с номером k в отсортированном списке всех файлов, где k % n == i-1 (i от 1 до n).
#                  Номер берётся по полному списку файлов выбранных каталогов (до пропусков), поэтому раздача не зависит от SKIP.
#   --out DIR      куда писать результаты (по умолчанию tests/t262/results)
#   --lines        печатать строки «путь<TAB>статус» ещё и в stdout
#   --list FILE    перепрогнать список тестов (имена относительно test262/test)
#   --print-sha    напечатать SHA test262, на который закреплён прогон, и выйти
# Результаты в DIR (суффикс _mod для --mod, .IofN для шарда):
#   results.tsv         по строке на тест: путь<TAB>PASS|FAIL|TIMEOUT|PANIC|SKIP, отсортировано по пути
#   results_strict.tsv  то же для второго прохода (только при STRICT=1)
#   results.json        итог: по группам/каталогам, по тегам features, причины, пропуски, повторы, время
#   last.txt            текст как раньше
# Старые файлы last.txt и fails.txt рядом с run.py пишутся только в старом режиме (без --shard и --all).
# Переменные: T262, JSVM, TMO (20), JOBS (4), LIMIT, MODMODE, STRICT=1 (второй проход в строгом режиме).
# Таймаут повторяется один раз (JOBS/2 процессов): итоговый статус — от повтора. PANIC — паника или аварийная остановка (сигнал).
# $262.detachArrayBuffer и $262.createRealm не поддержаны: заглушка печатает метку и бросает ошибку;
# тест, который из-за этого упал, получает SKIP (причина «не поддержано: …»), а не FAIL. Прошедший тест остаётся PASS.
import os, re, subprocess, sys, tempfile, collections, json, time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
PINNED_SHA = 'e4a5a93b463b02653ce963c58c9fabbfaec528d3'  # коммит tc39/test262, на котором считаются все цифры
T262 = os.environ.get('T262', os.path.join(HERE, 'test262'))
JSVM = os.environ.get('JSVM') or os.path.join(HERE, '..', '..', 'target', 'release', 'jsvm')
TMO = int(os.environ.get('TMO', '20'))
JOBS = int(os.environ.get('JOBS', '4'))
LIMIT = int(os.environ.get('LIMIT', '0'))  # 0 = без ограничения числа тестов на каталог (для отладки)
STRICT = bool(os.environ.get('STRICT'))
DIRS = ['language/expressions', 'language/statements', 'language/types', 'built-ins/Array', 'built-ins/Object',
        'built-ins/String', 'built-ins/Number', 'built-ins/Math', 'built-ins/JSON', 'built-ins/Map', 'built-ins/Set',
        'built-ins/Promise', 'built-ins/Symbol', 'built-ins/Proxy', 'built-ins/Reflect', 'built-ins/RegExp', 'built-ins/Date']
ALLDIRS = ['language', 'built-ins', 'annexB', 'intl402']
# модули ES: отдельный прогон (run.sh --mod), свой счёт; обычный прогон такие тесты пропускает
MODDIRS = ['language/module-code', 'language/import', 'language/export']
MOD_SKIP = {'import-bytes', 'immutable-arraybuffer'}
MODMODE = False
SKIP_FEATURES = {'Temporal', 'Atomics', 'SharedArrayBuffer', 'ShadowRealm', 'IsHTMLDDA', 'cross-realm', 'Intl.DurationFormat',
                 'Intl-enumeration', 'import-defer', 'source-phase-imports', 'FinalizationRegistry', 'WeakRef', 'host-gc-required',
                 'Atomics.waitAsync', 'immutable-arraybuffer', 'tail-call-optimization', 'json-parse-with-source'}
# Заглушки $262, которых в движке нет: честно «не поддержано» (метка в stdout), а не притворный успех.
UNSUPPORTED_MARK = 'Test262:Unsupported:'
SHIM = r"""
globalThis.print = function (s) { console.log(String(s)); };
var $262 = { global: globalThis, gc: function () {}, evalScript: function (s) { return (0, eval)(String(s)); },
  detachArrayBuffer: function () { console.log('Test262:Unsupported:detachArrayBuffer'); throw new Error('$262.detachArrayBuffer не поддержано'); },
  createRealm: function () { console.log('Test262:Unsupported:createRealm'); throw new Error('$262.createRealm не поддержано'); }, agent: {} };
"""
STATUSES = ['PASS', 'FAIL', 'TIMEOUT', 'PANIC', 'SKIP']

class R:
    __slots__ = ('st', 'why', 'features', 'flags', 'retried', 'secs')
    def __init__(self, st, why='', features=(), flags=(), retried=False):
        self.st, self.why, self.features, self.flags, self.retried, self.secs = st, why, tuple(features), tuple(flags), retried, 0.0

def read(p):
    with open(p, encoding='utf-8', errors='replace') as f: return f.read()

def meta(src):
    m = re.search(r'/\*---(.*?)---\*/', src, re.S)
    d = {'includes': [], 'flags': [], 'features': [], 'neg': None}
    if not m: return d
    y = m.group(1)
    def lst(key):
        mm = re.search(r'^%s:\s*\[(.*?)\]' % key, y, re.M | re.S)
        if mm: return [x.strip() for x in mm.group(1).split(',') if x.strip()]
        mm = re.search(r'^%s:\s*\n((?:\s+-.*\n?)+)' % key, y, re.M)
        if mm: return [x.strip()[1:].strip() for x in mm.group(1).splitlines() if x.strip()]
        return []
    d['includes'], d['flags'], d['features'] = lst('includes'), lst('flags'), lst('features')
    mm = re.search(r'^negative:\s*\n(?:\s+.*\n)*?\s+type:\s*(\w+)', y, re.M)
    if mm:
        ph = re.search(r'phase:\s*(\w+)', y)
        d['neg'] = (mm.group(1), ph.group(1) if ph else 'runtime')
    return d

HCACHE = {}
def harness(n):
    if n not in HCACHE: HCACHE[n] = read(os.path.join(T262, 'harness', n))
    return HCACHE[n]

def strict_eligible(fl):
    # во втором (строгом) проходе участвуют тесты, которые не запрещают строгий режим; onlyStrict и так идут строго
    return not MODMODE and 'noStrict' not in fl and 'raw' not in fl and 'module' not in fl

def run_one(path, strict=False):
    t0 = time.time(); r = run_one_(path, strict); r.secs = time.time() - t0; return r

def run_one_(path, strict=False):
    src = read(path); d = meta(src); fl = d['flags']; ft = d['features']
    def res(st, why='', retried=False): return R(st, why, ft, fl, retried)
    sk = SKIP_FEATURES & set(ft)
    if sk: return res('SKIP', 'feature: ' + sorted(sk)[0])
    if MODMODE:
        if 'module' not in fl or MOD_SKIP & set(ft): return res('SKIP', 'не модуль или нет поддержки')
    elif 'module' in fl: return res('SKIP', 'модуль (отдельный прогон --mod)')
    if os.path.basename(path).endswith('_FIXTURE.js'): return res('SKIP', 'FIXTURE')
    if MODMODE and 'raw' in fl: return res('SKIP', 'raw')
    if strict and not strict_eligible(fl): return res('SKIP', 'строгий проход не применим')
    parts = []
    if 'raw' in fl: parts = [src]
    else:
        parts = [SHIM, harness('assert.js'), harness('sta.js')]
        if 'async' in fl: parts.append(harness('doneprintHandle.js'))
        for i in d['includes']:
            try: parts.append(harness(i))
            except OSError: return res('SKIP', 'нет файла harness: ' + i)
        if not MODMODE: parts.append(src)
    text = '\n'.join(parts)
    if ('onlyStrict' in fl or strict) and not MODMODE: text = '"use strict";\n' + text
    with tempfile.NamedTemporaryFile('w', suffix='.js', delete=False, encoding='utf-8') as f:
        f.write(text); tmp = f.name
    try:
        def lim():
            try:
                import resource; resource.setrlimit(resource.RLIMIT_AS, (6 << 30, 6 << 30))
            except Exception: pass
        cmd = [JSVM, '--module', os.path.abspath(path), '--prelude', tmp, '--dom'] if MODMODE else [JSVM, tmp, '--dom']
        r = subprocess.run(cmd, capture_output=True, timeout=TMO, preexec_fn=lim, cwd=os.path.dirname(path))
        out = r.stdout.decode('utf-8', 'replace'); err = r.stderr.decode('utf-8', 'replace')
        code = r.returncode
    except subprocess.TimeoutExpired:
        return res('TIMEOUT', 'таймаут')
    except Exception as e:
        return res('FAIL', 'раннер: %s' % e)
    finally:
        try: os.unlink(tmp)
        except OSError: pass
    errl = next((l for l in err.splitlines() if 'исключение' in l or (l.startswith('ошибка') and 'необработанный отказ обещания' not in l) or 'panicked' in l), '')  # необработанный отказ обещания — не ошибка теста: хосты test262 его игнорируют
    if 'panicked' in err: return res('PANIC', 'ПАНИКА ' + errl[:150])
    if code < 0: return res('PANIC', 'аварийная остановка: сигнал %d' % -code)
    if code == 134 or code == 139: return res('PANIC', 'аварийная остановка: код %d' % code)
    unsup = sorted(set(re.findall(r'^%s(\S+)' % re.escape(UNSUPPORTED_MARK), out, re.M)))
    def notpass(why):
        if unsup: return res('SKIP', 'не поддержано: ' + ','.join('$262.' + u for u in unsup))
        return res('FAIL', why)
    if d['neg']:
        typ, ph = d['neg']
        if code != 0 and typ in err: return res('PASS')
        return notpass('ожидалась %s (%s); получено: %s' % (typ, ph, errl[:120] or 'нет ошибки'))
    if code != 0 or errl: return notpass(errl[:200] or 'код %d' % code)
    if 'async' in fl:
        if 'Test262:AsyncTestComplete' in out: return res('PASS')
        last = [l for l in out.strip().splitlines() if not l.startswith(UNSUPPORTED_MARK)]
        return notpass('async: ' + (last or ['нет вывода'])[-1][:150])
    return res('PASS')

def run_many(files, strict=False):
    # параллельный прогон; затем ОДИН повтор всех таймаутов (в меньшем числе процессов, чтобы не мешали друг другу)
    with ThreadPoolExecutor(JOBS) as ex: res = list(ex.map(lambda p: run_one(p, strict), files))
    idx = [i for i, r in enumerate(res) if r.st == 'TIMEOUT']
    recovered = 0
    if idx:
        with ThreadPoolExecutor(max(1, JOBS // 2)) as ex: again = list(ex.map(lambda i: run_one(files[i], strict), idx))
        for i, r in zip(idx, again):
            r.retried = True; res[i] = r
            if r.st != 'TIMEOUT': recovered += 1
    return res, {'retried': len(idx), 'recovered': recovered}

def norm(why): return re.sub(r"'[^']*'|\d+", '#', why)

def collect(rel, excl=()):
    base = os.path.join(T262, 'test', rel); res = []
    for root, ds, fs in os.walk(base):
        ds[:] = sorted(d for d in ds if os.path.relpath(os.path.join(root, d), os.path.join(T262, 'test')).replace(os.sep, '/') not in excl)
        for f in fs:
            if f.endswith('.js'): res.append(os.path.relpath(os.path.join(root, f), os.path.join(T262, 'test')).replace(os.sep, '/'))
    return res

def t262_sha():
    # настоящий SHA того, что лежит в T262 (из .git), для записи в итог
    try:
        return subprocess.run(['git', '-C', T262, 'rev-parse', 'HEAD'], capture_output=True, timeout=20).stdout.decode().strip() or 'неизвестно'
    except Exception: return 'неизвестно'

def main_list(lst):
    # перепрогон списка тестов (имена относительно test262/test, по одному на строку); печатает только итог и первые причины
    global MODMODE
    MODMODE = bool(os.environ.get('MODMODE'))
    names = [l.split('\t')[0].strip() for l in open(lst) if l.strip()]
    files = [os.path.join(T262, 'test', n) for n in names]
    results, _ = run_many(files)
    ok = [n for n, r in zip(names, results) if r.st == 'PASS']
    print('прошло %d из %d' % (len(ok), len([1 for r in results if r.st != 'SKIP'])))
    c = collections.Counter(norm(r.why) for r in results if r.st in ('FAIL', 'TIMEOUT', 'PANIC'))
    for w, n in c.most_common(15): print('  %5d  %s' % (n, w))

def counts_new(): return dict.fromkeys(STATUSES, 0)

def summarize(paths, results):
    # итоговые счётчики по статусам: общий, по группам (первый компонент), по каталогам (два компонента), по features
    tot, groups, dirs, feats = counts_new(), {}, {}, {}
    causes, skips = collections.Counter(), collections.Counter()
    for p, r in zip(paths, results):
        parts = p.split('/')
        for table, key in ((groups, parts[0]), (dirs, '/'.join(parts[:2]))):
            table.setdefault(key, counts_new())[r.st] += 1
        tot[r.st] += 1
        for f in (r.features or ('(без features)',)): feats.setdefault(f, counts_new())[r.st] += 1
        if r.st in ('FAIL', 'TIMEOUT', 'PANIC'): causes[(r.st, norm(r.why))] += 1
        if r.st == 'SKIP': skips[r.why] += 1
    return tot, groups, dirs, feats, causes, skips

def main():
    global MODMODE
    args = sys.argv[1:]
    if args and args[0] == '--list' and len(args) > 1: return main_list(args[1])
    if args and args[0] == '--print-sha': print(PINNED_SHA); return
    allmode = False; shard = None; outdir = os.path.join(HERE, 'results'); lines = False
    rest = []
    while args:
        a = args.pop(0)
        if not a.startswith('--'): rest.append(a); continue
        if a == '--mod': MODMODE = True
        elif a == '--all': allmode = True
        elif a == '--lines': lines = True
        elif a == '--shard' and args:
            m = re.fullmatch(r'(\d+)/(\d+)', args.pop(0))
            if not m or not (1 <= int(m.group(1)) <= int(m.group(2))): sys.exit('--shard i/n: нужно 1 <= i <= n, например 1/8')
            shard = (int(m.group(1)), int(m.group(2)))
        elif a == '--out' and args: outdir = args.pop(0)
        else: sys.exit('неизвестный параметр: ' + a)
    args = rest
    if not os.path.isdir(T262): sys.exit('нет каталога test262: ' + T262 + ' (запускай через run.sh: он скачает test262 на закреплённый коммит)')
    if os.environ.get('MODMODE'): MODMODE = True
    dirs = args or (MODDIRS if MODMODE else (ALLDIRS if allmode else DIRS))
    excl = set(MODDIRS) if (allmode and not MODMODE and not args) else set()
    # один общий отсортированный список файлов всех выбранных каталогов; раздача по шардам — по номеру в нём
    allf = set()
    for rel in dirs:
        fs = sorted(collect(rel, excl))
        if LIMIT: fs = fs[:LIMIT]
        allf.update(fs)
    allf = sorted(allf)
    nall = len(allf)
    if shard: allf = [p for k, p in enumerate(allf) if k % shard[1] == shard[0] - 1]
    t0 = time.time()
    results, retry = run_many([os.path.join(T262, 'test', p) for p in allf])
    strict_res, strict_retry = None, None
    if STRICT:
        # второй проход: те же тесты в строгом режиме; onlyStrict уже шли строго — берём тот же результат
        todo = [i for i, r in enumerate(results) if r.st != 'SKIP' and 'onlyStrict' not in r.flags and strict_eligible(r.flags)]
        sres, strict_retry = run_many([os.path.join(T262, 'test', allf[i]) for i in todo], strict=True)
        strict_res = {allf[i]: r for i, r in zip(todo, sres)}
        for p, r in zip(allf, results):
            if r.st != 'SKIP' and 'onlyStrict' in r.flags: strict_res[p] = r
    elapsed = time.time() - t0
    # ---- файлы результатов
    tag = ('_mod' if MODMODE else '') + ('.%dof%d' % shard if shard else '')
    os.makedirs(outdir, exist_ok=True)
    def tsv(path, rows):
        with open(path, 'w', encoding='utf-8') as f: f.write(''.join('%s\t%s\n' % (p, st) for p, st in rows))
    rows = [(p, r.st) for p, r in zip(allf, results)]
    tsv(os.path.join(outdir, 'results%s.tsv' % tag), rows)
    if strict_res is not None: tsv(os.path.join(outdir, 'results_strict%s.tsv' % tag), sorted((p, r.st) for p, r in strict_res.items()))
    if lines: sys.stdout.write(''.join('%s\t%s\n' % x for x in rows))
    # ---- сводка по каталогам из командной строки (как раньше)
    stats = collections.OrderedDict(); sub = collections.defaultdict(lambda: [0, 0]); causes = collections.Counter(); fails = []
    tp = tt = 0
    for rel in dirs:
        p = t = 0
        for f, r in zip(allf, results):
            if not (f == rel or f.startswith(rel + '/')) or r.st == 'SKIP': continue
            t += 1; s2 = f[len(rel) + 1:].split('/')[0]
            sub[(rel, s2)][1] += 1
            if r.st == 'PASS': p += 1; sub[(rel, s2)][0] += 1
            else:
                causes[(rel.split('/')[0], norm(r.why))] += 1
                fails.append('%s\t%s' % (f, r.why))
        stats[rel] = (p, t); tp += p; tt += t
        print('%-28s %5d / %-5d  %5.1f%%' % (rel, p, t, 100.0 * p / t if t else 0), flush=True)
    line = 'ИТОГО %d / %d  %.1f%%' % (tp, tt, 100.0 * tp / tt if tt else 0)
    print(line)
    tot, groups, jdirs, feats, jcauses, skips = summarize(allf, results)
    print('СТАТУСЫ: ' + '  '.join('%s %d' % (s, tot[s]) for s in STATUSES) + ('  (шард %d/%d: %d из %d файлов)' % (shard + (len(allf), nall)) if shard else ''))
    if strict_res is not None:
        sc = collections.Counter(r.st for r in strict_res.values())
        print('СТРОГИЙ ПРОХОД: ' + '  '.join('%s %d' % (s, sc.get(s, 0)) for s in STATUSES))
    out = [('%-28s %5d / %-5d  %5.1f%%' % (k, a, b, 100.0 * a / b if b else 0)) for k, (a, b) in stats.items()] + [line, '', 'По подкаталогам (больше всего падающих):']
    for (rel, s2), (a, b) in sorted(sub.items(), key=lambda x: x[1][0] - x[1][1])[:50]:
        out.append('  %-45s упало %4d из %-4d' % (rel + '/' + s2, b - a, b))
    out += ['', 'Самые массовые причины падения:']
    for (top, why), n in causes.most_common(40): out.append('  %5d  %s' % (n, why))
    legacy = list(out)
    out += ['', 'Падения по тегу features (не прошло, всего):']
    bad = lambda c: c['FAIL'] + c['TIMEOUT'] + c['PANIC']
    for f, c in sorted(feats.items(), key=lambda x: (-bad(x[1]), x[0]))[:40]:
        if bad(c): out.append('  %-40s %5d из %-5d' % (f, bad(c), sum(c.values()) - c['SKIP']))
    out += ['', 'Пропуски (SKIP) по причинам:']
    for why, n in skips.most_common(20): out.append('  %5d  %s' % (n, why))
    out.append('')
    with open(os.path.join(outdir, 'last%s.txt' % tag), 'w', encoding='utf-8') as f: f.write('\n'.join(out) + '\n')
    nonpass = [{'path': p, 'status': r.st, 'why': r.why, 'features': list(r.features)} for p, r in zip(allf, results) if r.st != 'PASS']
    js = collections.OrderedDict([
        ('t262_sha', t262_sha()), ('pinned_sha', PINNED_SHA), ('mode', 'module' if MODMODE else 'script'),
        ('dirs', dirs), ('shard', '%d/%d' % shard if shard else None), ('files_in_list', nall), ('files_run_here', len(allf)),
        ('totals', tot), ('pass_of_run', '%d/%d' % (tot['PASS'], len(allf) - tot['SKIP'])),
        ('groups', groups), ('dirs_detail', jdirs), ('features', feats),
        ('causes', [{'status': s, 'why': w, 'n': n} for (s, w), n in sorted(jcauses.items(), key=lambda x: (-x[1], x[0]))]),
        ('skips', dict(sorted(skips.items()))), ('timeout_retry', retry), ('unpassed', nonpass)])
    if strict_res is not None:
        js['strict'] = {'totals': {s: sum(1 for r in strict_res.values() if r.st == s) for s in STATUSES}, 'timeout_retry': strict_retry,
                        'unpassed': [{'path': p, 'status': r.st, 'why': r.why} for p, r in sorted(strict_res.items()) if r.st != 'PASS']}
    js['timing'] = {'seconds': round(elapsed, 1), 'jobs': JOBS, 'tmo': TMO,
                    'slowest': [[p, round(r.secs, 2)] for p, r in sorted(zip(allf, results), key=lambda x: -x[1].secs)[:15]]}
    with open(os.path.join(outdir, 'results%s.json' % tag), 'w', encoding='utf-8') as f: json.dump(js, f, ensure_ascii=False, indent=1, sort_keys=False)
    # старый режим: last.txt и fails.txt рядом с run.py
    if not shard and not allmode:
        with open(os.path.join(HERE, ('last_mod.txt' if MODMODE else 'last.txt')), 'w') as f: f.write('\n'.join(legacy) + '\n')
        with open(os.path.join(HERE, ('fails_mod.txt' if MODMODE else 'fails.txt')), 'w') as f: f.write('\n'.join(fails) + '\n')

main()
