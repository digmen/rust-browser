#!/usr/bin/env python3
"""Ворота качества: сравнивает результаты прогона с базовой линией и печатает «РЕГРЕССИИ НЕТ» / «РЕГРЕССИЯ: ...».

Чистый Python 3, без зависимостей, без сборки. Запуск и в CI, и локально:

  python3 .github/scripts/gate.py --runsh run_sh.txt --t262 t262_results/

Входы
  --runsh ФАЙЛ   вывод jspack/tests/run.sh (строка «тестов пройдено полностью: N из M; строк эталона совпало: A из B»
                 и строки «FAIL имя: ...»). Допустим префикс времени перед строкой (как в CI).
  --t262 ПУТЬ    файл или каталог (рекурсивно *.tsv) с результатами test262: строки «путь<TAB>PASS|FAIL|TIMEOUT|PANIC|SKIP»
                 (путь относительно test262/test; после статуса допустим третий столбец с причиной). Строки на «#» пропускаются,
                 «# test262_sha=<sha>» сверяется с закреплённым SHA. Можно указывать несколько раз (шарды).
  --skip-runsh / --skip-t262   явно не проверять эту часть (без флага отсутствие входа = красный).
Конфиг
  --baseline ci/baseline.json   --suites jspack/tests/t262/suites.json   --baseline-dir jspack/tests/t262/baseline
Выход
  таблица «метрика | база | сейчас | Δ | вердикт» и баннер: в stdout и в $GITHUB_STEP_SUMMARY (или --summary ФАЙЛ);
  --out-dir КАТАЛОГ: полные списки (lost_*.txt, new_green_*.txt) для артефакта.
Код возврата
  0 регрессии нет, база актуальна · 1 РЕГРЕССИЯ (упала метрика, путь из базы стал красным, запущено меньше, SKIP больше,
  нет входных данных) · 2 ошибка конфигурации/базы · 3 регрессии нет, но есть новые зелёные: базу нужно обновить
  (--allow-stale делает код 0 и оставляет предупреждение).
Защита от подгонки: в базе хранятся число запущенных тестов (ran) и число SKIP; меньше запущенных или больше SKIP = красный.
Режима «--update» нет и не будет: базу обновляют только руками, отдельным коммитом (ci/baseline.json + t262/baseline/*.txt).
"""
import argparse, glob, json, os, re, sys

STATUSES = ('PASS', 'FAIL', 'TIMEOUT', 'PANIC', 'SKIP')
SEVERITY = {'SKIP': 0, 'PASS': 1, 'FAIL': 2, 'TIMEOUT': 3, 'PANIC': 4}  # при дублях пути побеждает худший (SKIP слабее всего)
RUNSH_RE = re.compile(r'тестов пройдено полностью:\s*(\d+)\s+из\s+(\d+);\s*строк эталона совпало:\s*(\d+)\s+из\s+(\d+)')
FAIL_RE = re.compile(r'\bFAIL\s+(\S+?):\s')
SHA_RE = re.compile(r'^#\s*test262_sha\s*=\s*([0-9a-fA-F]{7,40})')
LIST_LIMIT_SUMMARY = 30
LIST_LIMIT_STDOUT = 200


class Report:
    def __init__(self):
        self.rows = []       # (метрика, база, сейчас, Δ, вердикт)
        self.red = []        # причины красного
        self.stale = []      # причины «база устарела»
        self.notes = []      # строки текста под таблицей
        self.files = {}      # имя -> список строк (полные списки)

    def row(self, name, base, now, lower_is_better=False, red=None, stale=False, text=None):
        """Добавляет строку. red: True/False — решение о красном; по умолчанию красный, если метрика ухудшилась."""
        if isinstance(base, int) and isinstance(now, int):
            d = now - base
            delta = '%+d' % d if d else '0'
            worse = d > 0 if lower_is_better else d < 0
            better = d < 0 if lower_is_better else d > 0
        else:
            delta, worse, better = '', False, False
        if red is None:
            red = worse
        if red:
            verdict = 'КРАСНЫЙ'
            self.red.append(text or '%s: было %s, стало %s' % (name, base, now))
        elif stale and better:
            verdict = 'выше базы'
            self.stale.append('%s: было %s, стало %s' % (name, base, now))
        else:
            verdict = 'ок'
        self.rows.append((name, str(base), str(now), delta, verdict))


def die(msg):
    print('gate.py: ' + msg, file=sys.stderr)
    sys.exit(2)


def load_json(path):
    try:
        with open(path, encoding='utf-8') as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        die('не прочитать %s: %s' % (path, e))


def read_lines(path):
    with open(path, encoding='utf-8', errors='replace') as f:
        return f.read().splitlines()


# ---------- tests/js (run.sh) ----------

def check_runsh(rep, path, base):
    b = base['tests_js']
    try:
        lines = read_lines(path)
    except OSError as e:
        rep.row('tests/js: вывод run.sh', 'есть', 'нет файла', red=True,
                text='tests/js: нет вывода run.sh (%s)' % e)
        return
    m = None
    fails = []
    for l in lines:
        mm = RUNSH_RE.search(l)
        if mm:
            m = mm
        f = FAIL_RE.search(l)
        if f:
            fails.append(f.group(1))
    if not m:
        rep.row('tests/js: итоговая строка run.sh', 'есть', 'не найдена', red=True,
                text='tests/js: в выводе run.sh нет итоговой строки (прогон оборвался?)')
        return
    full, total, lines_ok, lines_total = (int(x) for x in m.groups())
    rep.row('tests/js: полностью пройдено', b['full'], full, stale=True,
            text='tests/js: полностью пройдено упало: %d -> %d' % (b['full'], full))
    rep.row('tests/js: строк эталона совпало', b['lines'], lines_ok, stale=True,
            text='tests/js: строк эталона совпало упало: %d -> %d' % (b['lines'], lines_ok))
    # меньше запущенных = красный (защита от удаления/пропуска тестов)
    rep.row('tests/js: тестов запущено', b['total'], total,
            text='tests/js: запущено меньше тестов: %d -> %d' % (b['total'], total))
    rep.row('tests/js: строк эталона всего', b['lines_total'], lines_total,
            text='tests/js: строк эталона всего меньше: %d -> %d' % (b['lines_total'], lines_total))
    known = set(b.get('known_fail', []))
    now_fail = set(fails)
    new_red = sorted(now_fail - known)
    new_green = sorted(known - now_fail)
    if len(now_fail) != total - full:
        rep.notes.append('tests/js: строк FAIL %d, а непройденных по итогу %d: вывод неполный' % (len(now_fail), total - full))
        rep.red.append('tests/js: число строк FAIL не сходится с итогом')
    if new_red:
        rep.red.append('tests/js: стали красными %d: %s' % (len(new_red), ', '.join(new_red[:6])))
        rep.notes.append('tests/js новые красные: ' + ', '.join(new_red))
    if new_green:
        rep.stale.append('tests/js: стали зелёными %d: %s' % (len(new_green), ', '.join(new_green[:6])))
        rep.notes.append('tests/js новые зелёные (убрать из known_fail в ci/baseline.json): ' + ', '.join(new_green))


# ---------- test262 ----------

def iter_tsv(paths):
    for p in paths:
        if os.path.isdir(p):
            for f in sorted(glob.glob(os.path.join(p, '**', '*.tsv'), recursive=True)):
                yield f
        else:
            yield p


def read_t262(paths, errors):
    """Возвращает (path -> статус, sha или None). Дубли склеиваются по худшему статусу."""
    res = {}
    sha = None
    nfiles = 0
    for f in iter_tsv(paths):
        try:
            lines = read_lines(f)
        except OSError as e:
            errors.append('не прочитать %s: %s' % (f, e))
            continue
        nfiles += 1
        for l in lines:
            if not l.strip():
                continue
            if l.startswith('#'):
                m = SHA_RE.match(l)
                if m:
                    sha = m.group(1).lower()
                continue
            parts = l.split('\t')
            if len(parts) < 2 or parts[1].strip() not in STATUSES:
                errors.append('%s: непонятная строка: %r' % (os.path.basename(f), l[:80]))
                continue
            p, st = parts[0].strip(), parts[1].strip()
            if p not in res or SEVERITY[st] > SEVERITY[res[p]]:
                res[p] = st
    return res, sha, nfiles


def group_of(path, groups):
    best, blen = None, -1
    for name, g in groups.items():
        for pre in g['prefixes']:
            if path.startswith(pre) and len(pre) > blen:
                best, blen = name, len(pre)
    return best


def check_t262(rep, paths, base, suites, bdir, allow_sha=None):
    errors = []
    res, sha, nfiles = read_t262(paths, errors)
    if errors:
        for e in errors[:10]:
            rep.notes.append('test262 вход: ' + e)
        rep.red.append('test262: %d строк входа непонятны или файлы нечитаемы' % len(errors))
    if nfiles == 0:
        rep.row('test262: файлы результатов', 'есть', 'нет', red=True, text='test262: нет файлов результатов')
        return
    pinned = base.get('test262_sha') or suites.get('test262_sha')
    sha = sha or allow_sha
    if sha:
        if pinned and not (pinned.lower().startswith(sha) or sha.startswith(pinned.lower())):
            rep.row('test262: SHA набора', pinned[:8], sha[:8], red=True,
                    text='test262: другой SHA набора (%s вместо %s): база неприменима' % (sha[:8], pinned[:8]))
        else:
            rep.row('test262: SHA набора', pinned[:8] if pinned else '-', sha[:8], red=False)
    else:
        rep.notes.append('test262: SHA набора во входе не указан (строка «# test262_sha=...»): не проверено')

    groups = suites['groups']
    by_group = {g: {} for g in groups}
    outside = 0
    for p, st in res.items():
        g = group_of(p, groups)
        if g is None:
            outside += 1
            continue
        by_group[g][p] = st
    if outside:
        rep.notes.append('test262: %d путей вне известных групп (не учтены)' % outside)

    for gname, gdef in groups.items():
        enforce = gdef.get('enforce', True)
        b = base['test262'].get(gname)
        if b is None:
            die('в ci/baseline.json нет группы test262 «%s»' % gname)
        cur = by_group[gname]
        cnt = {s: 0 for s in STATUSES}
        for st in cur.values():
            cnt[st] += 1
        ran = cnt['PASS'] + cnt['FAIL'] + cnt['TIMEOUT'] + cnt['PANIC']
        tag = 'test262 %s' % gname + ('' if enforce else ' (справочно)')
        try:
            base_pass = set(l for l in read_lines(os.path.join(bdir, gdef['baseline'])) if l.strip())
        except OSError as e:
            die('нет файла базы %s: %s' % (os.path.join(bdir, gdef['baseline']), e))
        if len(base_pass) != b['pass']:
            die('база рассинхронизирована: %s содержит %d путей, а в baseline.json pass=%d'
                % (gdef['baseline'], len(base_pass), b['pass']))

        if not cur and (b['ran'] or b['skip']):
            rep.row(tag + ': результаты группы', 'есть', 'нет', red=enforce,
                    text='%s: группа не запускалась (нет ни одной строки)' % tag)
        rep.row(tag + ': прошло', b['pass'], cnt['PASS'], stale=enforce, red=None if enforce else False,
                text='%s: прошло меньше: %d -> %d' % (tag, b['pass'], cnt['PASS']))
        rep.row(tag + ': запущено', b['ran'], ran, stale=enforce, red=None if enforce else False,
                text='%s: запущено меньше тестов: %d -> %d' % (tag, b['ran'], ran))
        rep.row(tag + ': SKIP', b['skip'], cnt['SKIP'], lower_is_better=True, stale=enforce, red=None if enforce else False,
                text='%s: SKIP больше: %d -> %d' % (tag, b['skip'], cnt['SKIP']))
        rep.row(tag + ': PANIC', b['panic'], cnt['PANIC'], lower_is_better=True, red=None if enforce else False,
                text='%s: ПАНИКИ больше: %d -> %d' % (tag, b['panic'], cnt['PANIC']))
        rep.row(tag + ': TIMEOUT', b['timeout'], cnt['TIMEOUT'], lower_is_better=True, red=None if enforce else False,
                text='%s: таймаутов больше: %d -> %d' % (tag, b['timeout'], cnt['TIMEOUT']))

        # путь из базы, ставший не PASS (красный, пропущенный или вообще не запущенный)
        lost = sorted((p, cur.get(p, 'НЕТ В ВЫВОДЕ')) for p in base_pass if cur.get(p) != 'PASS')
        green = sorted(p for p, st in cur.items() if st == 'PASS' and p not in base_pass)
        if lost:
            rep.files['lost_%s.txt' % gname] = ['%s\t%s' % x for x in lost]
            if enforce:
                kinds = {}
                for _, st in lost:
                    kinds[st] = kinds.get(st, 0) + 1
                rep.red.append('%s: %d путей из базы больше не проходят (%s), например %s'
                               % (tag, len(lost), ', '.join('%s %d' % kv for kv in sorted(kinds.items())), lost[0][0]))
            rep.notes.append('%s: из базы стали не PASS: %d' % (tag, len(lost)) + _head(['%s [%s]' % x for x in lost]))
        if green:
            rep.files['new_green_%s.txt' % gname] = green
            if enforce:
                rep.stale.append('%s: новых зелёных %d (внести в jspack/tests/t262/baseline/%s)' % (tag, len(green), gdef['baseline']))
            rep.notes.append('%s: новые зелёные (нужно обновить базу вручную): %d' % (tag, len(green)) + _head(green))


def _head(items):
    shown = items[:LIST_LIMIT_SUMMARY]
    s = '\n' + '\n'.join('  ' + x for x in shown)
    if len(items) > len(shown):
        s += '\n  ... и ещё %d (полный список: артефакт --out-dir / лог)' % (len(items) - len(shown))
    return s


# ---------- вывод ----------

def banner(rep, allow_stale):
    if rep.red:
        shown = '; '.join(rep.red[:5])
        more = ' (и ещё %d)' % (len(rep.red) - 5) if len(rep.red) > 5 else ''
        return 'РЕГРЕССИЯ: ' + shown + more
    if rep.stale:
        tail = 'база устарела, обновите ручным коммитом' if not allow_stale else 'база устарела (предупреждение)'
        return 'РЕГРЕССИИ НЕТ (%s): %s' % (tail, '; '.join(rep.stale[:3]) + ('...' if len(rep.stale) > 3 else ''))
    return 'РЕГРЕССИИ НЕТ'


def render(rep, ban):
    out = ['## Ворота: ' + ban, '', '| метрика | база | сейчас | Δ | вердикт |', '|---|---:|---:|---:|---|']
    for r in rep.rows:
        out.append('| ' + ' | '.join(r) + ' |')
    if rep.red:
        out += ['', '### Красное']
        out += ['- ' + x for x in rep.red]
    if rep.stale:
        out += ['', '### Нужно обновить базу (вручную, отдельным коммитом)']
        out += ['- ' + x for x in rep.stale]
    if rep.notes:
        out += ['', '### Подробности']
        for n in rep.notes:
            out.append(n if '\n' in n else '- ' + n)
    return '\n'.join(out) + '\n'


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    root = os.path.abspath(os.path.join(here, '..', '..'))
    ap = argparse.ArgumentParser(description='ворота качества')
    ap.add_argument('--runsh')
    ap.add_argument('--t262', action='append', default=[])
    ap.add_argument('--skip-runsh', action='store_true')
    ap.add_argument('--skip-t262', action='store_true')
    ap.add_argument('--baseline', default=os.path.join(root, 'ci', 'baseline.json'))
    ap.add_argument('--suites', default=os.path.join(root, 'jspack', 'tests', 't262', 'suites.json'))
    ap.add_argument('--baseline-dir', default=os.path.join(root, 'jspack', 'tests', 't262', 'baseline'))
    ap.add_argument('--sha', help='SHA test262, если его нет во входных файлах')
    ap.add_argument('--summary', default=os.environ.get('GITHUB_STEP_SUMMARY'))
    ap.add_argument('--out-dir')
    ap.add_argument('--allow-stale', action='store_true', help='новые зелёные не дают кода 3 (только предупреждение)')
    a = ap.parse_args()

    base = load_json(a.baseline)
    suites = load_json(a.suites)
    rep = Report()

    if a.skip_runsh:
        rep.notes.append('tests/js: не проверялось (--skip-runsh)')
    elif not a.runsh:
        rep.row('tests/js: вывод run.sh', 'есть', 'не передан', red=True, text='tests/js: вывод run.sh не передан')
    else:
        check_runsh(rep, a.runsh, base)

    if a.skip_t262:
        rep.notes.append('test262: не проверялось (--skip-t262)')
    elif not a.t262:
        rep.row('test262: результаты', 'есть', 'не переданы', red=True, text='test262: результаты не переданы')
    else:
        check_t262(rep, a.t262, base, suites, a.baseline_dir, a.sha)

    ban = banner(rep, a.allow_stale)
    text = render(rep, ban)
    print(text)
    # полные списки (с ограничением) в лог
    for name, lines in sorted(rep.files.items()):
        print('--- %s (%d) ---' % (name, len(lines)))
        print('\n'.join(lines[:LIST_LIMIT_STDOUT]))
        if len(lines) > LIST_LIMIT_STDOUT:
            print('... и ещё %d' % (len(lines) - LIST_LIMIT_STDOUT))
    if a.summary:
        try:
            with open(a.summary, 'a', encoding='utf-8') as f:
                f.write(text)
        except OSError as e:
            print('gate.py: не записать summary: %s' % e, file=sys.stderr)
    if a.out_dir:
        os.makedirs(a.out_dir, exist_ok=True)
        for name, lines in rep.files.items():
            with open(os.path.join(a.out_dir, name), 'w', encoding='utf-8') as f:
                f.write('\n'.join(lines) + '\n')
    print(ban)
    if rep.red:
        sys.exit(1)
    if rep.stale and not a.allow_stale:
        sys.exit(3)
    sys.exit(0)


if __name__ == '__main__':
    main()
