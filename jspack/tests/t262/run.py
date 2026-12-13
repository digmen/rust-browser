#!/usr/bin/env python3
# Прогон официального набора test262 против нашего движка jsvm. Запуск через run.sh.
# Каждый тест — отдельный процесс с таймаутом, параллельно. Режим: нестрогий, а для onlyStrict — строгий.
import os, re, subprocess, sys, tempfile, collections
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
T262 = os.environ.get('T262', os.path.join(HERE, 'test262'))
JSVM = os.environ.get('JSVM') or os.path.join(HERE, '..', '..', 'target', 'release', 'jsvm')
TMO = int(os.environ.get('TMO', '20'))
JOBS = int(os.environ.get('JOBS', '4'))
LIMIT = int(os.environ.get('LIMIT', '0'))  # 0 = без ограничения числа тестов на каталог (для отладки)
DIRS = ['language/expressions', 'language/statements', 'language/types', 'built-ins/Array', 'built-ins/Object',
        'built-ins/String', 'built-ins/Number', 'built-ins/Math', 'built-ins/JSON', 'built-ins/Map', 'built-ins/Set',
        'built-ins/Promise', 'built-ins/Symbol', 'built-ins/Proxy', 'built-ins/Reflect', 'built-ins/RegExp', 'built-ins/Date']
# модули ES: отдельный прогон (run.sh --mod), свой счёт; обычный прогон такие тесты пропускает
MODDIRS = ['language/module-code', 'language/import', 'language/export']
MOD_SKIP = {'top-level-await', 'dynamic-import', 'import.meta', 'import-attributes', 'json-modules', 'import-bytes', 'immutable-arraybuffer'}
MODMODE = False
SKIP_FEATURES = {'Temporal', 'Atomics', 'SharedArrayBuffer', 'ShadowRealm', 'IsHTMLDDA', 'cross-realm', 'Intl.DurationFormat',
                 'Intl-enumeration', 'import-defer', 'source-phase-imports', 'FinalizationRegistry', 'WeakRef', 'host-gc-required',
                 'Atomics.waitAsync', 'immutable-arraybuffer', 'tail-call-optimization', 'json-parse-with-source'}
SHIM = r"""
globalThis.print = function (s) { console.log(String(s)); };
var $262 = { global: globalThis, gc: function () {}, evalScript: function (s) { return (0, eval)(String(s)); },
  detachArrayBuffer: function () { throw new Error('detachArrayBuffer не поддерживается'); },
  createRealm: function () { throw new Error('createRealm не поддерживается'); }, agent: {} };
"""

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

def run_one(path):
    src = read(path); d = meta(src); fl = d['flags']
    if SKIP_FEATURES & set(d['features']): return ('skip', '')
    if MODMODE:
        if 'module' not in fl or MOD_SKIP & set(d['features']): return ('skip', '')
    elif 'module' in fl: return ('skip', '')
    if os.path.basename(path).endswith('_FIXTURE.js'): return ('skip', '')
    if MODMODE and 'raw' in fl: return ('skip', '')
    parts = []
    if 'raw' in fl: parts = [src]
    else:
        parts = [SHIM, harness('assert.js'), harness('sta.js')]
        if 'async' in fl: parts.append(harness('doneprintHandle.js'))
        for i in d['includes']:
            try: parts.append(harness(i))
            except OSError: return ('skip', '')
        if not MODMODE: parts.append(src)
    text = '\n'.join(parts)
    if 'onlyStrict' in fl and not MODMODE: text = '"use strict";\n' + text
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
        return ('fail', 'таймаут')
    except Exception as e:
        return ('fail', 'раннер: %s' % e)
    finally:
        try: os.unlink(tmp)
        except OSError: pass
    errl = next((l for l in err.splitlines() if 'исключение' in l or (l.startswith('ошибка') and 'необработанный отказ обещания' not in l) or 'panicked' in l), '')  # необработанный отказ обещания — не ошибка теста: хосты test262 его игнорируют
    if 'panicked' in err: return ('fail', 'ПАНИКА ' + errl[:150])
    if d['neg']:
        typ, ph = d['neg']
        if code != 0 and typ in err: return ('pass', '')
        return ('fail', 'ожидалась %s (%s); получено: %s' % (typ, ph, errl[:120] or 'нет ошибки'))
    if code != 0 or errl: return ('fail', errl[:200] or 'код %d' % code)
    if 'async' in fl:
        if 'Test262:AsyncTestComplete' in out: return ('pass', '')
        return ('fail', 'async: ' + (out.strip().splitlines() or ['нет вывода'])[-1][:150])
    return ('pass', '')

def collect(rel):
    base = os.path.join(T262, 'test', rel); res = []
    for root, ds, fs in os.walk(base):
        ds.sort()
        for f in sorted(fs):
            if f.endswith('.js'): res.append(os.path.join(root, f))
    return res

def main_list(lst):
    # перепрогон списка тестов (имена относительно test262/test, по одному на строку); печатает только итог и первые причины
    global MODMODE
    MODMODE = bool(os.environ.get('MODMODE'))
    names = [l.split('\t')[0].strip() for l in open(lst) if l.strip()]
    files = [os.path.join(T262, 'test', n) for n in names]
    with ThreadPoolExecutor(JOBS) as ex: results = list(ex.map(run_one, files))
    ok = [n for n, (st, w) in zip(names, results) if st == 'pass']
    print('прошло %d из %d' % (len(ok), len([1 for r in results if r[0] != 'skip'])))
    c = collections.Counter(re.sub(r"'[^']*'|\d+", '#', w) for st, w in results if st == 'fail')
    for w, n in c.most_common(15): print('  %5d  %s' % (n, w))

def main():
    if len(sys.argv) > 2 and sys.argv[1] == '--list': return main_list(sys.argv[2])
    if not os.path.isdir(T262): sys.exit('нет каталога test262: ' + T262 + ' (git clone --depth 1 https://github.com/tc39/test262 ...)')
    global MODMODE
    args = sys.argv[1:]
    if args and args[0] == '--mod': MODMODE = True; args = args[1:]
    dirs = args or (MODDIRS if MODMODE else DIRS)
    stats = collections.OrderedDict(); sub = collections.defaultdict(lambda: [0, 0]); causes = collections.Counter(); fails = []
    tp = tt = 0
    for rel in dirs:
        files = collect(rel)
        if LIMIT: files = files[:LIMIT]
        with ThreadPoolExecutor(JOBS) as ex: results = list(ex.map(run_one, files))
        p = t = 0
        for f, (st, why) in zip(files, results):
            if st == 'skip': continue
            t += 1; s2 = os.path.relpath(f, os.path.join(T262, 'test', rel)).split(os.sep)[0]
            sub[(rel, s2)][1] += 1
            if st == 'pass': p += 1; sub[(rel, s2)][0] += 1
            else:
                causes[(rel.split('/')[0], re.sub(r"'[^']*'|\d+", '#', why))] += 1
                fails.append('%s\t%s' % (os.path.relpath(f, os.path.join(T262, 'test')), why))
        stats[rel] = (p, t); tp += p; tt += t
        print('%-28s %5d / %-5d  %5.1f%%' % (rel, p, t, 100.0 * p / t if t else 0), flush=True)
    line = 'ИТОГО %d / %d  %.1f%%' % (tp, tt, 100.0 * tp / tt if tt else 0)
    print(line)
    out = [('%-28s %5d / %-5d  %5.1f%%' % (k, a, b, 100.0 * a / b if b else 0)) for k, (a, b) in stats.items()] + [line, '', 'По подкаталогам (больше всего падающих):']
    for (rel, s2), (a, b) in sorted(sub.items(), key=lambda x: x[1][0] - x[1][1])[:50]:
        out.append('  %-45s упало %4d из %-4d' % (rel + '/' + s2, b - a, b))
    out += ['', 'Самые массовые причины падения:']
    for (top, why), n in causes.most_common(40): out.append('  %5d  %s' % (n, why))
    with open(os.path.join(HERE, ('last_mod.txt' if MODMODE else 'last.txt')), 'w') as f: f.write('\n'.join(out) + '\n')
    with open(os.path.join(HERE, ('fails_mod.txt' if MODMODE else 'fails.txt')), 'w') as f: f.write('\n'.join(fails) + '\n')

main()
