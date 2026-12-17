# Пиковая память всех процессов браузера: у каждого берём пик, посчитанный ядром (proc_pid_rusage),
# и складываем. /usr/bin/time видит только головной процесс, поэтому им мерить нельзя.
#   python3 tools/mem_diag/measure_tree.py ours <папка сборки> <сайт|адрес>
#   python3 tools/mem_diag/measure_tree.py chrome <сайт|адрес>        (отдельный Chrome без окна, свой пустой профиль)
# Сайты по имени: HN, Wikipedia, lib.ru, GitHub, YouTube. Выход: одна строка JSON (МиБ).
# RB_TMO: предохранитель от зависшего браузера, секунды (по умолчанию 1800). RB_CHROME_SECS: сколько ждать Chrome (25).
import ctypes, subprocess, sys, time, os, json, tempfile, shutil, signal
LIB = ctypes.CDLL('/usr/lib/libproc.dylib')
CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
SITES = {'HN': 'https://news.ycombinator.com/', 'Wikipedia': 'https://en.wikipedia.org/wiki/Rust_(programming_language)',
         'lib.ru': 'http://lib.ru/', 'GitHub': 'https://github.com/', 'YouTube': 'https://www.youtube.com/'}

def usage(pid):
    b = (ctypes.c_uint64 * 64)()
    if LIB.proc_pid_rusage(pid, 4, ctypes.byref(b)) != 0: return None
    return b[2 + 7] / 2**20, b[2 + 28] / 2**20  # сейчас, пик за жизнь

def tree(root):
    out = subprocess.run(['ps', '-axo', 'pid=,ppid=,command='], capture_output=True, text=True).stdout
    ch, cmd = {}, {}
    for line in out.split('\n'):
        f = line.split(None, 2)
        if len(f) == 3:
            ch.setdefault(int(f[1]), []).append(int(f[0])); cmd[int(f[0])] = f[2]
    res, st = [], [root]
    while st:
        x = st.pop(); res.append(x); st += ch.get(x, [])
    return res, cmd

def kind(c):
    if '--type=' in c: return c.split('--type=')[1].split()[0]
    return 'jsvm' if '/jsvm ' in c else 'browser'

def watch(p, limit, stop_when_done):
    peak, kinds, t0 = {}, {}, time.time()
    while time.time() - t0 < limit:
        if stop_when_done and p.poll() is not None: break
        pids, cmd = tree(p.pid)
        for x in pids:
            u = usage(x)
            if u:
                peak[x] = max(peak.get(x, 0), u[1])
                k = kind(cmd.get(x, ''))
                if kinds.get(x, 'browser') == 'browser': kinds[x] = k  # у завершившегося процесса имя пропадает
        time.sleep(0.1)
    return peak, kinds, round(time.time() - t0, 1)

def result(peak, kinds, secs):
    by = {}
    for x, v in peak.items(): by[kinds[x]] = by.get(kinds[x], 0) + v
    page = max([v for x, v in peak.items() if kinds[x] == 'renderer'] or [sum(peak.values())])  # у нас вкладка — все процессы
    return dict(total_mb=round(sum(peak.values())), page_mb=round(page), procs=len(peak), by_kind={k: round(v) for k, v in by.items()}, secs=secs)

def ours(art, url):
    rj = tempfile.mktemp(suffix='.json')
    env = dict(os.environ, RB_JSVM=art + '/jspack/target/release/jsvm')
    p = subprocess.Popen([art + '/layout/target/release/browser', '--test', url, '--report-json', rj], env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    peak, kinds, secs = watch(p, int(os.environ.get('RB_TMO', 1800)), True)
    hung = p.poll() is None
    if hung: os.killpg(p.pid, signal.SIGKILL)
    rep = {}
    try: rep = json.load(open(rj))
    except Exception: pass
    return dict(result(peak, kinds, secs), hung=hung, first_frame_ms=rep.get('first_frame_ms'), js_errors=len(rep.get('js_errors', [])))

def chrome(url):
    prof = tempfile.mkdtemp(prefix='chprof')
    p = subprocess.Popen([CHROME, '--headless=new', '--user-data-dir=' + prof, '--no-first-run', '--no-default-browser-check',
                          '--window-size=1280,800', url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    peak, kinds, secs = watch(p, int(os.environ.get('RB_CHROME_SECS', 25)), False)
    os.killpg(p.pid, signal.SIGTERM)
    try: p.wait(10)
    except Exception: os.killpg(p.pid, signal.SIGKILL)
    shutil.rmtree(prof, ignore_errors=True)
    return result(peak, kinds, secs)

if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == 'ours': site = sys.argv[3]; r = ours(sys.argv[2], SITES.get(site, site)); who = os.path.basename(sys.argv[2].rstrip('/'))
    elif len(sys.argv) == 3 and sys.argv[1] == 'chrome': site = sys.argv[2]; r = chrome(SITES.get(site, site)); who = 'chrome'
    else: sys.exit('использование: measure_tree.py ours <папка сборки> <сайт|адрес> | chrome <сайт|адрес>')
    print(json.dumps(dict(who=who, site=site, **r), ensure_ascii=False), flush=True)
