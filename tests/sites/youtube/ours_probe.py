#!/usr/bin/env python3
"""Зонд страницы в нашем движке: jsvm --open URL --serve, команды по stdin (eval / tick).

Тот же probe_page.js, что в Chrome (chrome_probe.mjs), плюс разбор журнала движка (сеть, исключения, MISS).
Печатает только имена и числа. Не собирает ничего, пишет JSON в --out.

  RB_JSVM=<путь>/jsvm python3 tests/sites/youtube/ours_probe.py --url https://www.youtube.com/ --out ours.json
"""
import argparse, json, os, re, subprocess, sys, threading, time
from urllib.parse import urlsplit

HERE = os.path.dirname(os.path.abspath(__file__))
ap = argparse.ArgumentParser()
ap.add_argument('--url', default='https://www.youtube.com/')
ap.add_argument('--out')
ap.add_argument('--jsvm', default=os.environ.get('RB_JSVM', 'jsvm'))
ap.add_argument('--viewport', default='1280x800')
ap.add_argument('--tick', type=int, default=3000, help='сколько мс виртуального времени ждать после зонда')
ap.add_argument('--js', help='доп. выражение (тело функции с return), результат в поле extra')
ap.add_argument('--timeout', type=int, default=240)
ap.add_argument('--vtime', default='10000', help='JSVM_VTIME: бюджет виртуального времени загрузки, мс')
a = ap.parse_args()

# команды идут по строкам: убираем строчные комментарии и переводы строк из probe_page.js
probe = ' '.join(l for l in open(os.path.join(HERE, 'probe_page.js'), encoding='utf8').read().splitlines() if not l.lstrip().startswith('//'))
probe = probe.strip().rstrip(';')

env = dict(os.environ, JSVM_MISS='1', NET_LOG='1', JSVM_VTIME=a.vtime)
p = subprocess.Popen([a.jsvm, '--open', a.url, '--viewport', a.viewport, '--serve'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=subprocess.PIPE, env=env, bufsize=0)
ev = {'frames': 0, 'done': 0}
err_lines = []
def rd_out():
    for line in iter(p.stdout.readline, b''):
        if line.startswith(b'FRAME '): ev['frames'] += 1
        elif line.strip() == b'DONE': ev['done'] += 1
def rd_err():
    for line in iter(p.stderr.readline, b''):
        err_lines.append(line.decode('utf8', 'replace').rstrip('\n'))
threading.Thread(target=rd_out, daemon=True).start(); threading.Thread(target=rd_err, daemon=True).start()
def wait(cond, what):
    t0 = time.time()
    while not cond():
        if p.poll() is not None: sys.exit(f'jsvm завершился раньше времени ({what}), код {p.returncode}')
        if time.time() - t0 > a.timeout: p.kill(); sys.exit(f'таймаут: {what}')
        time.sleep(0.1)
def cmd(s): p.stdin.write((s + '\n').encode('utf8')); p.stdin.flush()

t0 = time.time()
wait(lambda: ev['frames'] >= 1, 'первый кадр')
t_first = time.time() - t0
# 1) запуск зонда на живой странице, 2) время идёт (тики), 3) забрать результат
cmd("eval window.__P = null; " + probe + ".then(r => { window.__P = JSON.stringify(r); }); return 'started'")
wait(lambda: ev['done'] >= 1, 'eval зонда')
cmd(f'tick {a.tick}'); wait(lambda: ev['done'] >= 2, 'tick')
cmd('eval return String(window.__P)'); wait(lambda: ev['done'] >= 3, 'чтение результата')
if a.js:
    cmd('eval ' + ' '.join(a.js.split('\n'))); wait(lambda: ev['done'] >= 4, 'доп. eval')
cmd('quit'); time.sleep(0.5)
try: p.wait(timeout=10)
except Exception: p.kill()
time.sleep(0.3)

res = None; extra = None
evl = [l[len('eval: '):] for l in err_lines if l.startswith('eval: ')]   # started, JSON зонда, [доп.]
if len(evl) > 1:
    try: res = json.loads(evl[1])
    except Exception: pass
if a.js and len(evl) > 2: extra = evl[2]

net = []; uncaught = []; script_fail = []; miss = None; other = []
for l in err_lines:
    m = re.match(r'^СЕТЬ (\d+) (\w+) (\S+) (\d+) байт (\d+) мс', l)
    if m:
        u = urlsplit(m.group(3)); net.append({'status': int(m.group(1)), 'm': m.group(2), 'host': u.hostname, 'path': u.path[:90], 'bytes': int(m.group(4)), 'ms': int(m.group(5))}); continue
    m = re.match(r'^СЕТЬ (повтор|ошибка|\d+ жду)', l)
    if m: net.append({'err': l[:140]}); continue
    if l.startswith('Uncaught') or l.startswith('необработанное исключение') or 'необработанный отказ' in l: uncaught.append(l[:200]); continue
    if ':: исключение:' in l or l.startswith('скрипт ') or l.startswith('модуль '): script_fail.append(l[:200]); continue
    if l.startswith('MISS '):
        try: miss = json.loads(l[5:])
        except Exception: pass
        continue
# страница могла вывести MISS только при выходе; ищем и там
out = {'url': a.url, 'first_frame_s': round(t_first, 1), 'probe': res, 'extra': extra, 'network': net, 'uncaught': uncaught, 'script_failures': script_fail, 'MISS': miss,
       'log_lines': len(err_lines)}
txt = json.dumps(out, ensure_ascii=False, indent=1)
if a.out: open(a.out, 'w', encoding='utf8').write(txt)
else: print(txt)
