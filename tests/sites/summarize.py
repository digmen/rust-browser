#!/usr/bin/env python3
"""Сводит сырые логи обхода (папка RAW из run.sh) в итоги: miss_<сайт>.txt, miss_ALL.txt, summary.tsv.

    python3 -I summarize.py RAW OUT

В итоги идут только имена, числа и тексты сообщений об ошибках движка. HTML, тексты страниц и картинки не читаются и не пишутся.
Класс исключения ставится по тексту сообщения правилами ниже (эвристика, не доказательство): см. classify().
"""
import json
import os
import re
import sys

# ---- словари имён для классификации ------------------------------------------------------------------
# Имена Web API: конструкторы, глобальные функции и методы/свойства DOM, которых у страницы вправе ждать от браузера.
WEB = set("""
IntersectionObserver ResizeObserver MutationObserver PerformanceObserver ReportingObserver BroadcastChannel MessageChannel
MessagePort Worker SharedWorker ServiceWorker WebSocket EventSource XMLHttpRequest fetch Request Response Headers FormData
URL URLSearchParams AbortController AbortSignal Blob File FileReader TextEncoder TextDecoder CompressionStream DecompressionStream
ReadableStream WritableStream TransformStream Image Audio Option Notification Intl.Segmenter CSSStyleSheet DOMParser XMLSerializer
Range Selection DOMRect DOMMatrix DOMPoint CustomEvent Event KeyboardEvent MouseEvent PointerEvent TouchEvent FocusEvent InputEvent
CustomElementRegistry customElements ShadowRoot attachShadow adoptedStyleSheets matchMedia getComputedStyle getSelection
requestAnimationFrame cancelAnimationFrame requestIdleCallback cancelIdleCallback queueMicrotask structuredClone reportError
setTimeout clearTimeout setInterval clearInterval postMessage atob btoa addEventListener removeEventListener
dispatchEvent querySelector querySelectorAll getElementById getElementsByClassName getElementsByTagName getAttribute setAttribute
removeAttribute hasAttribute closest matches contains append prepend before after remove replaceWith insertAdjacentHTML
insertAdjacentElement insertAdjacentText appendChild removeChild insertBefore replaceChild cloneNode importNode createElement
createElementNS createTextNode createDocumentFragment createRange createTreeWalker createNodeIterator elementFromPoint
elementsFromPoint scrollIntoView scrollTo scrollBy focus blur click getBoundingClientRect getClientRects animate getAnimations
observe unobserve disconnect takeRecords classList dataset style attributes children childNodes parentNode parentElement
sendBeacon vibrate share requestFullscreen exitFullscreen requestPointerLock setPointerCapture releasePointerCapture
canPlayType play pause load getContext toDataURL toBlob decode createObjectURL revokeObjectURL open close send abort
getItem setItem removeItem clear key localStorage sessionStorage indexedDB caches cookieStore crypto subtle getRandomValues
randomUUID navigator location history performance console screen visualViewport devicePixelRatio innerWidth innerHeight
speechSynthesis Intl Temporal WebAssembly OffscreenCanvas ImageBitmap createImageBitmap WebGLRenderingContext
AudioContext webkitAudioContext MediaSource MediaRecorder MediaStream RTCPeerConnection Credential PasswordCredential
PublicKeyCredential PerformanceNavigation PerformanceTiming CloseWatcher IntersectionObserverEntry ResizeObserverEntry TrustedTypes trustedTypes
""".split())
# Встроенное JS (ECMAScript): если не нашлось, это дыра движка, а не Web API.
ES = set("""
at flatMap flat findLast findLastIndex replaceAll matchAll fromEntries hasOwn groupBy toSorted toReversed toSpliced with
allSettled any trimStart trimEnd padStart padEnd description getOwnPropertyDescriptors BigInt Symbol WeakRef FinalizationRegistry
AggregateError SuppressedError AsyncContext globalThis Proxy Reflect Atomics SharedArrayBuffer DataView Float64Array Uint8Array Int32Array
""".split())
# Не Web API: то, что страница проверяет у Node, сборщиков и расширений (чаще это проба typeof, а не настоящая нужда).
NODE = set("require global define exports module process Buffer __dirname __filename setImmediate clearImmediate MSApp opera Windows".split())
PROBE_PREFIX = ("__REACT_DEVTOOLS", "__REDUX", "__VUE", "__NEXT", "__APOLLO")
# Имена объектов, чьи члены относятся к Web API.
WEB_OBJECTS = {"document", "window", "navigator", "location", "history", "console", "performance", "localStorage", "sessionStorage",
               "crypto", "screen", "self", "globalThis", "visualViewport", "customElements", "CSS", "speechSynthesis"}

MISSING_RE = re.compile(r"^(?P<n>[^\s]+(?: [^\s]+)*?) is not (?:defined|a function|a constructor|iterable)\b")
READ_RE = re.compile(r"^Cannot (?:read|set) propert(?:y|ies) of (?:undefined|null) \((?:reading|setting) '(?P<p>[^']*)'\)")
ENGINE_HINTS = ("SyntaxError", "Unexpected token", "Invalid regular expression", "Maximum call stack", "out of memory",
                "internal", "panic", "не поддерж", "unsupported", "not implemented", "unimplemented", "Unexpected end",
                "Invalid or unexpected", "Invalid array length", "Invalid string length",
                "Cannot find module", "Failed to resolve module", "os error", "Failed to execute")

C_ENGINE, C_WEB, C_PAGE = "ошибка движка", "нет Web API", "ошибка страницы"


def classify(msg):
    """Класс исключения по тексту. Правила:
    - SyntaxError, переполнение стека, внутренние сообщения, ошибки загрузки модулей («Cannot find module», data: не поддержан), «Failed to execute» (наша собственная проверка аргументов Web API: проверять по Chrome), «X is not a function», где X встроенное JS (ES) -> «ошибка движка»;
    - «X is not defined / a function / a constructor», где последнее звено имени X (или объект X) из словаря Web API -> «нет Web API»;
    - «Cannot read properties of undefined (reading 'p')», где p из словаря Web API (ждали веб-объект, пришло undefined) -> «нет Web API»;
    - остальное (имена самой страницы, её данные) -> «ошибка страницы»."""
    m = msg.split(": ", 1)[1] if re.match(r"^\w*Error: ", msg) else msg
    if any(h in msg for h in ENGINE_HINTS):
        return C_ENGINE
    r = MISSING_RE.match(m)
    if r:
        name = r.group("n")
        last = re.split(r"[.\s()]+", name.strip(". "))[-1] if name else ""
        first = re.split(r"[.\s(]+", name)[0]
        if last in ES and "is not a function" in m:
            return C_ENGINE
        if last in WEB or name in WEB or first in WEB_OBJECTS:
            return C_WEB
        return C_PAGE
    r = READ_RE.match(m)
    if r:
        return C_WEB if r.group("p") in WEB else C_PAGE
    return C_PAGE


def signature(msg):
    """Сообщение -> короткий ключ «что именно мешает» для свода по сайтам (без разных минифицированных имён страницы)."""
    m = msg.split(": ", 1)[1] if re.match(r"^\w*Error: ", msg) else msg
    r = READ_RE.match(m)
    if r:
        return "читают ." + r.group("p") + " у undefined/null"
    r = MISSING_RE.match(m)
    if r:
        n = r.group("n")
        kind = "функцию" if "a function" in m else "конструктор" if "a constructor" in m else "имя" if "defined" in m else "итерируемое"
        last = re.split(r"[.\s()]+", n.strip(". "))[-1]
        if len(last) <= 2:
            return "вызов минифицированного имени (" + kind + ")"
        return "нет " + kind + " " + n
    if "Cannot find module" in m or "Failed to resolve module" in m:
        return "import модуля data: (нет поддержки)"
    return m[:60]


def web_kind(name):
    """Что за имя в MISS: «Web» и «JS» — известное стандартное; «Node/проба» — проверка Node, сборщика или расширения; «?» — не опознано (имя самой страницы или метод без известного объекта)."""
    n = name.lstrip(".")
    if n in NODE or n.startswith(PROBE_PREFIX):
        return "Node/проба"
    if n in WEB:
        return "Web"
    if n in ES:
        return "JS"
    return "?"


# ---- разбор логов -----------------------------------------------------------------------------------
ERR_LINE = re.compile(r"исключение:|^Uncaught|Error: |ошибка в таймере|необработанный отказ|загрузка оборвалась|кадр не собран|ошибка в обработчике")
MISS_LINE = re.compile(r"^MISS (\{.*\})\s*$")


def read(p):
    try:
        with open(p, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def norm_err(line):
    """Строка журнала -> «Тип: сообщение» без адреса скрипта, не длиннее 140 знаков."""
    s = line.strip()
    s = re.sub(r"^модуль \S+ :: исключение: ", "", s)
    s = re.sub(r"^(\S+ )?\S+ :: исключение: ", "", s)
    s = re.sub(r"^(Uncaught |ошибка необработанный отказ обещания: |ошибка в таймере: )", "", s)
    s = re.sub(r"data:\S*", "data:...", s)
    s = re.sub(r"https?://\S+", "<url>", s)
    return s[:140]


def short_url(u):
    """Адрес без запроса и без фрагмента, не длиннее 60 знаков (в запросах бывают чужие данные)."""
    return re.split(r"[?#]", u)[0][:60] or "-"


def parse_site(d):
    key = os.path.basename(d)
    url = read(os.path.join(d, "url.txt")).strip()
    rec = {"key": key, "url": url}
    try:
        rep = json.load(open(os.path.join(d, "report.json"), encoding="utf-8"))
    except (OSError, ValueError):
        rep = None
    rec["report"] = rep is not None
    rec["test_rc"] = read(os.path.join(d, "test.rc")).strip()
    rec["jsvm_rc"] = read(os.path.join(d, "jsvm.rc")).strip()
    rec["js_errors"] = len(rep.get("js_errors", [])) if rep else None
    rec["nodes"] = rep.get("nodes") if rep else None
    rec["url_final"] = rep.get("url_final", "") if rep else ""
    rec["ready"] = (rep.get("net") or {}).get("ready") if rep else None
    boxes = texts = None
    for l in read(os.path.join(d, "test.err")).splitlines():
        m = re.match(r"^сцена \S+: коробок (\d+) текстов (\d+)", l)
        if m:
            boxes, texts = int(m.group(1)), int(m.group(2))
    rec["boxes"], rec["texts"] = boxes, texts
    miss = {}
    for l in read(os.path.join(d, "jsvm.err")).splitlines():
        m = MISS_LINE.match(l)
        if m:
            try:
                miss = json.loads(m.group(1))
            except ValueError:
                pass
    rec["miss"] = miss
    errs = {}
    for l in read(os.path.join(d, "engine.log")).splitlines():
        if ERR_LINE.search(l):
            e = norm_err(l)
            errs[e] = errs.get(e, 0) + 1
    rec["errors"] = sorted(((c, classify(e), e) for e, c in errs.items()), key=lambda x: (-x[0], x[2]))
    return rec


def write_site(out, r):
    lines = [f"# {r['key']} {r['url']}",
             f"# коробок {r['boxes']} текстов {r['texts']} узлов {r['nodes']} js_errors {r['js_errors']} страница готова: {r['ready']}, итоговый адрес: {short_url(r['url_final'])} (отчёт --report-json: {'есть' if r['report'] else 'НЕТ'}; коды выхода: --test {r['test_rc']}, jsvm {r['jsvm_rc']}; 142 = лимит времени)",
             "# MISS топ-20: имя<TAB>обращений<TAB>вид (Web/JS/Node-проба/?). «.имя» = вызов метода, которого нет (объект не известен); просто имя = пропавшее глобальное имя (бывает и проба typeof)"]
    top = sorted(r["miss"].items(), key=lambda x: (-x[1], x[0]))[:20]
    lines += [f"{k}\t{n}\t{web_kind(k)}" for k, n in top] or ["(MISS пуст)"]
    lines.append("# необработанные исключения JS (по журналу движка --test): число<TAB>класс<TAB>сообщение")
    lines += [f"{c}\t{cl}\t{e}" for c, cl, e in r["errors"]] or ["(нет)"]
    with open(os.path.join(out, f"miss_{r['key']}.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def main():
    raw, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    order = read(os.path.join(raw, "order.txt")).split()
    dirs = sorted((os.path.join(raw, n) for n in os.listdir(raw) if os.path.isdir(os.path.join(raw, n))))
    dirs.sort(key=lambda p: order.index(os.path.basename(p)) if os.path.basename(p) in order else 99)
    recs = [parse_site(d) for d in dirs]
    agg = {}
    for r in recs:
        write_site(out, r)
        for k, n in r["miss"].items():
            a = agg.setdefault(k, [0, 0, []])
            a[0] += n
            a[1] += 1
            a[2].append(r["key"])
    with open(os.path.join(out, "summary.tsv"), "w", encoding="utf-8") as f:
        f.write("сайт\tкоробок\tтекстов\tMISS_топ5\tjs_errors\tисключений_по_классам\tготова\tитоговый_адрес\n")
        for r in recs:
            top5 = ", ".join(f"{k} {n}" for k, n in sorted(r["miss"].items(), key=lambda x: (-x[1], x[0]))[:5]) or "-"
            cls = {}
            for c, cl, _ in r["errors"]:
                cls[cl] = cls.get(cl, 0) + c
            cs = ", ".join(f"{k} {v}" for k, v in sorted(cls.items())) or "-"
            f.write(f"{r['key']}\t{r['boxes']}\t{r['texts']}\t{top5}\t{r['js_errors']}\t{cs}\t{r['ready']}\t{short_url(r['url_final'])}\n")
    sig = {}
    for r in recs:
        for c, cl, e in r["errors"]:
            a = sig.setdefault(signature(e), [0, []])
            a[0] += c
            if r["key"] not in a[1]:
                a[1].append(r["key"])
    comb = {}
    for k, v in agg.items():
        comb[("MISS " + k)] = (v[1], v[0], v[2])
    for k, v in sig.items():
        comb["исключение: " + k] = (len(v[1]), v[0], v[1])
    top = sorted(comb.items(), key=lambda x: (-x[1][0], -x[1][1], x[0]))
    ranked = sorted(agg.items(), key=lambda x: (-x[1][1], -x[1][0], x[0]))
    lines = ["# свод MISS по всем сайтам: имя<TAB>сайтов<TAB>обращений всего<TAB>вид (Web/JS/Node-проба/?)<TAB>где",
             "# порядок: сначала по числу сайтов, затем по числу обращений"]
    lines += [f"{k}\t{v[1]}\t{v[0]}\t{web_kind(k)}\t{','.join(v[2])}" for k, v in ranked[:60]]
    allerr = {}
    for r in recs:
        for c, cl, e in r["errors"]:
            a = allerr.setdefault((cl, e), [0, []])
            a[0] += c
            a[1].append(r["key"])
    lines.append("# ТОП мешающего (MISS-имена и сигнатуры исключений вместе): ключ<TAB>сайтов<TAB>обращений/штук<TAB>где")
    lines += [f"{k}\t{v[0]}\t{v[1]}\t{','.join(v[2])}" for k, v in top[:20]]
    lines.append("# исключения по всем сайтам: число<TAB>класс<TAB>сообщение<TAB>где")
    lines += [f"{v[0]}\t{cl}\t{e}\t{','.join(v[1])}" for (cl, e), v in sorted(allerr.items(), key=lambda x: (-x[1][0], x[0][1]))]
    with open(os.path.join(out, "miss_ALL.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print(open(os.path.join(out, "summary.tsv"), encoding="utf-8").read())


if __name__ == "__main__":
    main()
