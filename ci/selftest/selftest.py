#!/usr/bin/env python3
"""Самопроверка gate.py без сборки: чистый вход -> «РЕГРЕССИИ НЕТ», испорченные входы -> «РЕГРЕССИЯ».

  python3 ci/selftest/selftest.py

Малые входы лежат рядом (ci/selftest/*). Вторая часть берёт НАСТОЯЩУЮ базу (ci/baseline.json + t262/baseline/*.txt),
строит из неё идеальный вход и проверяет: чистый = «РЕГРЕССИИ НЕТ», выкинутый путь / лишний SKIP / SHA = «РЕГРЕССИЯ».
Код возврата 0, если все проверки прошли.
"""
import json, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..'))
GATE = os.path.join(ROOT, '.github', 'scripts', 'gate.py')
fails = []


def run(args, summary=None):
    cmd = [sys.executable, GATE] + args
    env = dict(os.environ)
    env.pop('GITHUB_STEP_SUMMARY', None)
    r = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8', env=env)
    return r.returncode, r.stdout + r.stderr


def check(name, rc, out, want_rc, want_text):
    ok = rc == want_rc and want_text in out
    print('%s  %s (код %d, ждали %d, текст «%s»)' % ('OK  ' if ok else 'FAIL', name, rc, want_rc, want_text))
    if not ok:
        fails.append(name)
        print(out[-1500:])


def small(runsh=None, t262=None, extra=()):
    a = ['--baseline', os.path.join(HERE, 'baseline.json'), '--suites', os.path.join(HERE, 'suites.json'),
         '--baseline-dir', os.path.join(HERE, 'baseline')]
    a += ['--runsh', runsh] if runsh else ['--skip-runsh']
    a += ['--t262', t262] if t262 else ['--skip-t262']
    return a + list(extra)


def rd(p):
    with open(p, encoding='utf-8') as f:
        return f.read()


def wr(d, name, text):
    p = os.path.join(d, name)
    with open(p, 'w', encoding='utf-8') as f:
        f.write(text)
    return p


def part_small(tmp):
    ok_r, ok_t = os.path.join(HERE, 'runsh_ok.txt'), os.path.join(HERE, 't262_ok.tsv')
    t = rd(ok_t)
    r = rd(ok_r)
    check('чистый вход', *run(small(ok_r, ok_t)), 0, 'РЕГРЕССИИ НЕТ')
    check('вручную испорченный run.sh', *run(small(os.path.join(HERE, 'runsh_bad.txt'), ok_t)), 1, 'РЕГРЕССИЯ')
    check('вручную испорченный test262', *run(small(ok_r, os.path.join(HERE, 't262_bad.tsv'))), 1, 'РЕГРЕССИЯ')
    # run.sh: полностью пройдено упало
    check('run.sh: 7 из 10 вместо 8', *run(small(wr(tmp, 'r1', r.replace('полностью: 8', 'полностью: 7')), ok_t)), 1, 'РЕГРЕССИЯ')
    # run.sh: запущено меньше тестов (удалили тест)
    check('run.sh: запущено 9 из 10', *run(small(wr(tmp, 'r2', r.replace('8 из 10', '8 из 9')), ok_t)), 1, 'запущено меньше')
    # run.sh: нет итоговой строки
    check('run.sh: нет итога', *run(small(wr(tmp, 'r3', 'FAIL t09: совпало\n'), ok_t)), 1, 'нет итоговой строки')
    check('run.sh: нет файла', *run(small(os.path.join(tmp, 'нет.txt'), ok_t)), 1, 'РЕГРЕССИЯ')
    # run.sh: известный красный стал зелёным -> база устарела, код 3
    r_green = r.replace('FAIL t10: совпало строк 6 из       5, код выхода 1\n', '').replace('8 из 10;', '9 из 10;')
    check('run.sh: новый зелёный', *run(small(wr(tmp, 'r4', r_green), ok_t)), 3, 'база устарела')
    check('run.sh: новый зелёный, --allow-stale', *run(small(wr(tmp, 'r4', r_green), ok_t, ['--allow-stale'])), 0, 'РЕГРЕССИИ НЕТ')
    # test262: путь из базы стал FAIL / TIMEOUT / PANIC
    for st in ('FAIL', 'TIMEOUT', 'PANIC'):
        check('t262: путь из базы -> ' + st,
              *run(small(ok_r, wr(tmp, 't1', t.replace('annexB/1.js\tPASS', 'annexB/1.js\t' + st)))), 1, 'РЕГРЕССИЯ')
    # путь из базы пропал из вывода
    check('t262: путь пропал', *run(small(ok_r, wr(tmp, 't2', t.replace('intl402/1.js\tPASS\n', '')))), 1, 'РЕГРЕССИЯ')
    # подгонка: путь из базы стал SKIP
    check('t262: путь -> SKIP', *run(small(ok_r, wr(tmp, 't3', t.replace('annexB/2.js\tPASS', 'annexB/2.js\tSKIP')))), 1, 'SKIP больше')
    # подгонка: лишний SKIP при тех же PASS
    check('t262: лишний SKIP', *run(small(ok_r, wr(tmp, 't4', t + 'annexB/9.js\tSKIP\n'))), 1, 'SKIP больше')
    # подгонка: запущено меньше при тех же PASS (убрали FAIL-строку)
    check('t262: меньше запущено', *run(small(ok_r, wr(tmp, 't5', t.replace('language/c/6.js\tFAIL\n', '')))), 1, 'запущено меньше')
    # паника/таймаут вместо FAIL: число паник выросло
    check('t262: ПАНИК больше', *run(small(ok_r, wr(tmp, 't6', t.replace('language/c/6.js\tFAIL', 'language/c/6.js\tPANIC')))), 1, 'ПАНИКИ больше')
    check('t262: TIMEOUT больше', *run(small(ok_r, wr(tmp, 't7', t.replace('language/c/6.js\tFAIL', 'language/c/6.js\tTIMEOUT')))), 1, 'таймаутов больше')
    # SHA
    check('t262: другой SHA', *run(small(ok_r, wr(tmp, 't8', t.replace('aaaaaaaa', 'bbbbbbbb', 1)))), 1, 'другой SHA')
    # мусор во входе
    check('t262: мусорная строка', *run(small(ok_r, wr(tmp, 't9', t + 'сломанная строка без табуляции\n'))), 1, 'РЕГРЕССИЯ')
    # группа не запускалась
    check('t262: группа module пропала', *run(small(ok_r, wr(tmp, 't10', t.replace('language/module-code/1.js\tPASS\n', '').replace('language/import/2.js\tPASS\n', '')))),
          1, 'РЕГРЕССИЯ')
    # новый зелёный
    check('t262: новый зелёный', *run(small(ok_r, wr(tmp, 't11', t.replace('language/c/6.js\tFAIL', 'language/c/6.js\tPASS')))), 3, 'новые зелёные')
    # staging справочно: свои зелёные красным не делают
    check('t262: staging зелёный не красит', *run(small(ok_r, wr(tmp, 't12', t.replace('staging/1.js\tFAIL', 'staging/1.js\tPASS')))), 0, 'РЕГРЕССИИ НЕТ')
    # без входов — красный
    check('нет входов', *run(['--baseline', os.path.join(HERE, 'baseline.json'), '--suites', os.path.join(HERE, 'suites.json'),
                              '--baseline-dir', os.path.join(HERE, 'baseline')]), 1, 'РЕГРЕССИЯ')
    # шарды: каталог с несколькими *.tsv
    d = os.path.join(tmp, 'shards')
    os.makedirs(d, exist_ok=True)
    lines = t.splitlines()
    wr(d, 'shard1.tsv', '\n'.join(lines[:len(lines) // 2]) + '\n')
    wr(d, 'shard2.tsv', '\n'.join(lines[len(lines) // 2:]) + '\n')
    check('t262: шарды из каталога', *run(small(ok_r, d)), 0, 'РЕГРЕССИИ НЕТ')


def part_real(tmp):
    base = json.load(open(os.path.join(ROOT, 'ci', 'baseline.json'), encoding='utf-8'))
    suites = json.load(open(os.path.join(ROOT, 'jspack', 'tests', 't262', 'suites.json'), encoding='utf-8'))
    bdir = os.path.join(ROOT, 'jspack', 'tests', 't262', 'baseline')
    tb = base['tests_js']
    runsh = ''.join('FAIL %s: совпало строк 1 из 2\n' % n for n in tb['known_fail'])
    runsh += '---\nтестов пройдено полностью: %d из %d; строк эталона совпало: %d из %d\n' % (tb['full'], tb['total'], tb['lines'], tb['lines_total'])
    rp = wr(tmp, 'real_runsh.txt', runsh)
    lines = ['# test262_sha=' + base['test262_sha']]
    first = {}
    for g, gd in suites['groups'].items():
        bd = base['test262'][g]
        paths = [l for l in rd(os.path.join(bdir, gd['baseline'])).splitlines() if l]
        pre = gd['prefixes'][0]
        first[g] = paths[0] if paths else None
        lines += [p + '\tPASS' for p in paths]
        nfail = bd['ran'] - bd['pass'] - bd['panic'] - bd['timeout']
        lines += ['%s_selftest/f%d.js\tFAIL' % (pre, i) for i in range(nfail)]
        lines += ['%s_selftest/p%d.js\tPANIC' % (pre, i) for i in range(bd['panic'])]
        lines += ['%s_selftest/t%d.js\tTIMEOUT' % (pre, i) for i in range(bd['timeout'])]
        lines += ['%s_selftest/s%d.js\tSKIP' % (pre, i) for i in range(bd['skip'])]
    text = '\n'.join(lines) + '\n'
    check('настоящая база: чистый вход', *run(['--runsh', rp, '--t262', wr(tmp, 'real_ok.tsv', text)]), 0, 'РЕГРЕССИИ НЕТ')
    p0 = first['built-ins']
    check('настоящая база: один путь built-ins стал FAIL',
          *run(['--runsh', rp, '--t262', wr(tmp, 'real_bad1.tsv', text.replace(p0 + '\tPASS', p0 + '\tFAIL', 1))]), 1, 'РЕГРЕССИЯ')
    check('настоящая база: лишний SKIP',
          *run(['--runsh', rp, '--t262', wr(tmp, 'real_bad2.tsv', text + 'language/_selftest/extra.js\tSKIP\n')]), 1, 'SKIP больше')
    check('настоящая база: tests/js 102 из 109',
          *run(['--runsh', wr(tmp, 'real_r2.txt', runsh.replace('полностью: %d' % tb['full'], 'полностью: %d' % (tb['full'] - 1))), '--t262', os.path.join(tmp, 'real_ok.tsv')]),
          1, 'РЕГРЕССИЯ')
    # согласованность базы: число строк файла = pass в baseline.json
    for g, gd in suites['groups'].items():
        n = len([l for l in rd(os.path.join(bdir, gd['baseline'])).splitlines() if l])
        ok = n == base['test262'][g]['pass']
        print('%s  база %s: %d путей, pass=%d' % ('OK  ' if ok else 'FAIL', g, n, base['test262'][g]['pass']))
        if not ok:
            fails.append('согласованность ' + g)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        part_small(tmp)
        part_real(tmp)
    print()
    if fails:
        print('САМОПРОВЕРКА: ПРОВАЛ: ' + ', '.join(fails))
        sys.exit(1)
    print('САМОПРОВЕРКА: всё прошло')


main()
