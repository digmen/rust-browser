// ---------- скрипты страницы ----------
function scriptType(el) {
  const t = (attrGet(el, 'type') || '').trim().toLowerCase(); const lang = attrGet(el, 'language');
  if (!t && (lang === null || lang === '' || /^javascript/i.test(lang))) return 'classic';
  if (/^(text|application)\/(x-)?(javascript|ecmascript|jscript|livescript)\d?(\.\d)?$/.test(t) || t === 'text/javascript1.5') return 'classic';
  if (t === 'module') return 'module';
  if (t === 'importmap') return 'importmap';
  return null;
}
const scriptStats = { run: 0, failed: 0, missing: [], module: 0 };
function execScript(el, src, name) {
  const prev = document._cur; document._cur = el;
  const ok = host.exec(src, name);
  document._cur = prev;
  scriptStats.run++; if (!ok) { scriptStats.failed++; fire(G, 'error', { message: 'Uncaught error in ' + name }, G.ErrorEvent); }
  return ok;
}
// скрипт type=module: внешний по адресу или встроенный («адрес страницы#inline-N»); document.currentScript у модулей null
function execModule(el, url) {
  const key = url === null ? PAGE.url.split('#')[0] + '#inline-' + (++inlineN) : url;
  const ok = host.execModule(key, url === null ? textOf(el) : null);
  scriptStats.run++;
  if (!ok) { scriptStats.failed++; fire(G, 'error', { message: 'Uncaught error in ' + key }, G.ErrorEvent); if (url !== null) fire(el, 'error'); }
  else if (url !== null) fire(el, 'load');
  return ok;
}
function scriptURL(el) { const v = attrGet(el, 'src'); if (v === null) return null; try { return new URLp(v, PAGE.url).href; } catch (e) { return ''; } }
// внешний скрипт: из сохранённых файлов; нет файла — событие error, как при сетевой ошибке
function runExternal(el, url) {
  const t = url ? offline(url) : null;
  if (t === null) { scriptStats.missing.push(url); netLog.push('SCRIPT ' + url + ' (нет файла)'); setTimeout(() => fire(el, 'error'), 0); return false; }
  execScript(el, t, url);
  fire(el, 'load');
  return true;
}
let pendingAsync = 0; const deferred = [];
function prepareScript(el, parserInserted) {
  if (el[S.started]) return; const type = scriptType(el); if (type === null) return;
  el[S.started] = true;
  if (type === 'importmap') { if (!host.importMap(textOf(el), PAGE.url)) netLog.push('IMPORTMAP (неверный JSON)'); return; }
  if (type === 'module') {
    scriptStats.module++; const murl = scriptURL(el); netLog.push('MODULE ' + (murl || '(inline)'));
    if (murl === '') { setTimeout(() => fire(el, 'error'), 0); return; }
    // модульные скрипты от разбора откладываются, как defer; остальные и async — по приходу
    if (parserInserted && attrIdx(el, 'async') < 0) { deferred.push(el); return; }
    pendingAsync++; setTimeout(() => { execModule(el, murl); pendingAsync--; maybeLoad(); }, 0); return;
  }
  if (attrIdx(el, 'nomodule') >= 0) return;
  const url = scriptURL(el);
  if (url === null) { const t = textOf(el); if (t.trim()) execScript(el, t, parserInserted ? 'inline#' + (++inlineN) : 'dynamic-inline#' + (++inlineN)); return; }
  if (parserInserted && attrIdx(el, 'async') < 0) { if (attrIdx(el, 'defer') >= 0) { deferred.push(el); return; } runExternal(el, url); return; }
  // async и вставленные скриптом: качаются фоном, выполняются по приходу (как в Chrome)
  pendingAsync++;
  const done = t => { if (t === null) { scriptStats.missing.push(url); fire(el, 'error'); } else { execScript(el, t, url); fire(el, 'load'); } pendingAsync--; maybeLoad(); };
  if (!url) { setTimeout(() => done(null), 0); return; }
  netAsync(url, 'GET', [], null, r => done(r && r[0] >= 200 && r[0] < 300 ? r[1] : null));
}
let inlineN = 0;
// <link rel=stylesheet|preload> из скрипта: файл стилей «загружен» на следующем шаге (страницы ждут это событие)
function linkInserted(el) {
  const rel = (attrGet(el, 'rel') || '').toLowerCase(); const href = attrGet(el, 'href');
  if (!href || !/(^|\s)(stylesheet|preload|modulepreload|prefetch)(\s|$)/.test(rel)) return;
  el[S.started] = true; netLog.push('LINK ' + rel + ' ' + href);
  setTimeout(() => fire(el, 'load'), 0);
}
function scriptInserted(el) { if (!el[S.parser]) prepareScript(el, false); }
function scriptSrcSet(el) { if (!el[S.started] && !el[S.parser] && connected(el)) prepareScript(el, false); }
let loadFired = false, domDone = false;
function maybeLoad() {
  if (loadFired || !domDone || pendingAsync > 0) return;
  loadFired = true;
  setTimeout(() => {
    document._ready = 'complete'; fire(document, 'readystatechange');
    const t = performance.now(); performance.timing.domComplete = performance.timeOrigin + t; performance.timing.loadEventStart = performance.timeOrigin + t;
    { const pt = performance.now(); for (const n of ['first-paint', 'first-contentful-paint']) perfPush(perfMake(PerformancePaintTiming.prototype, n, 'paint', pt, 0)); }
    fire(G, 'load'); fire(G, 'pageshow', { persisted: false }, G.PageTransitionEvent);
    performance.timing.loadEventEnd = performance.timeOrigin + performance.now();
  }, 0);
}

// ---------- загрузка страницы ----------
const document = newDocument(true);
G.document = document;
host.load = function (html, url) {
  delete G.setImmediate; delete G.clearImmediate;
  PAGE.url = url; PAGE.origin = new URLp(url).origin; G.origin = PAGE.origin; hist.stack[0].url = url;
  document._ready = 'loading';
  const b = new TreeBuilder(document, null);
  parsing.active = true;
  const toks = host.parse(html);
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i];
    if (t[0] === 1) {
      const el = b.start(t[1], t[2], t[3]);
      if (el && el[S.name] === 'script' && el[S.ns] === HTML_NS && !t[3]) {
        // собрать текст скрипта до закрывающего тега, затем выполнить, пока разбор стоит
        let j = i + 1; while (j < toks.length && toks[j][0] === 3) { b.text(toks[j][1]); j++; }
        if (j < toks.length && toks[j][0] === 2 && toks[j][1] === 'script') b.end('script');
        i = j;
        prepareScript(el, true);
      }
    }
    else if (t[0] === 2) b.end(t[1]);
    else if (t[0] === 3) b.text(t[1]);
    else if (t[0] === 4) b.comment(t[1]);
    else if (t[0] === 5) { const d = mkNode(DocumentType.prototype, 10, document); d[S.name] = (t[1].split(/\s+/)[0] || 'html').toLowerCase(); insertNodes(document, [d], null, true); }
  }
  b.ensureBody();
  parsing.active = false;
  document._ready = 'interactive';
  performance.timing.domInteractive = performance.timeOrigin + performance.now();
  fire(document, 'readystatechange');
  for (const el of deferred.splice(0)) { if (scriptType(el) === 'module') execModule(el, scriptURL(el)); else runExternal(el, scriptURL(el)); }
  performance.timing.domContentLoadedEventStart = performance.timeOrigin + performance.now();
  fire(document, 'DOMContentLoaded', { bubbles: true });
  performance.timing.domContentLoadedEventEnd = performance.timeOrigin + performance.now();
  domDone = true; maybeLoad();
};
host.report = function () {
  let els = 0, custom = 0, undef = 0; const undefNames = new Map();
  walkShadow(document, n => { if (n[S.type] === 1) { els++; if (n[S.ce] === 'custom') custom++; else if (n[S.ce] === 'undefined') { undef++; undefNames.set(n[S.name], (undefNames.get(n[S.name]) || 0) + 1); } } });
  return { elements: els, custom, undefinedCustom: undef, undefinedNames: Array.from(undefNames).sort((a, b) => b[1] - a[1]).slice(0, 15), defined: ceDefs.size,
    scripts: scriptStats, ready: document.readyState, title: document.title, url: PAGE.url, net: netLog.slice(0, 60), netCount: netLog.length, nav: navLog, listenerErrors: pageErrors.length, firstErrors: pageErrors.slice(0, 10), html: serialize(document.documentElement) };
};
// окно браузера: кадр страницы с номерами элементов и щелчки, пришедшие из окна
const jidEls = [];
let hoverSet = new Set();
function serializeJ(n) {
  const t = n[S.type];
  if (t !== 1) return serialize(n);
  const k = jidEls.length; jidEls.push(n);
  let s = '<' + n[S.name] + ' data-jid="' + k + '"';
  const live = n[S.name] === 'input' || n[S.name] === 'textarea';
  // выбор в списке хранится в свойстве selected (после смены пункта скриптом или окном): отдаём его как атрибут
  const optSet = n[S.name] === 'option' && n._sel !== undefined;
  for (const a of n[S.attrs]) if (!(live && (a.n === 'value' || a.n === 'checked')) && !(optSet && a.n === 'selected')) s += ' ' + a.n + '="' + escAttr(a.v) + '"';
  if (optSet && n._sel) s += ' selected=""';
  if (live && n.value) s += ' value="' + escAttr(String(n.value)) + '"';
  if (n[S.name] === 'input' && n.checked) s += ' checked=""';
  if (n === focused()) { s += ' data-focus=""'; if (editable(n)) { const c = caretOf(n); s += ' data-caret="' + c.a + ' ' + c.f + '"'; } }
  if (hoverSet.has(n)) s += ' data-hover=""';
  s += '>';
  if (n[S.ns] === HTML_NS && voidEls.has(n[S.name])) return s;
  // текст скрипта окну не нужен (раскладка его не показывает и не разбирает): отдаём пустой элемент с атрибутами
  if (n[S.name] === 'script') return s + '</script>';
  if (n[S.name] === 'template') s += serializeKids(n.content); else for (const c of kidsOf(n)) s += serializeJ(c);
  return s + '</' + n[S.name] + '>';
}
// мост геометрии (8A1): html документа, номер элемента в нём и номер этой сериализации; serializeJ назначает номера data-jid.
// Сериализация стоит дорого, поэтому повторяется только когда изменилось то, что в неё попадает: сам документ
// (docVersion), поле с фокусом, каретка в нём или наведение мыши.
let geo = null;
Object.defineProperty(G, '__rbGeo', { configurable: true, value: function (el) {
  const f = focused(); let caret = '';
  if (editable(f)) { const c = caretOf(f); caret = c.a + ' ' + c.f; }
  if (!geo || geo.doc !== docVersion || geo.focus !== f || geo.caret !== caret || geo.hover !== hoverSet) {
    const doc = docVersion;
    jidEls.length = 0;
    const html = serializeJ(document.documentElement);
    geo = { doc, focus: f, caret, hover: hoverSet, html, ids: new Map(jidEls.map((n, i) => [n, i])), serial: geo ? geo.serial + 1 : 1 };
  }
  const id = geo.ids.get(el);
  return [id === undefined ? -1 : id, geo.html, geo.serial];
} });
host.frame = function () { jidEls.length = 0; return JSON.stringify({ url: PAGE.url, title: document.title, nav: navLog.splice(0), html: serializeJ(document.documentElement) }); };
// отладка: выполнить выражение на живой странице (команда eval)
host.eval = function (src) { try { return String(Function(src)()); } catch (e) { return 'ошибка: ' + e; } };
// действия по умолчанию после щелчка: ссылка, подпись, флажок, переключатель, кнопка отправки
function submitForm(form, submitter) {
  if (!form) return;
  if (!fire(form, 'submit', { bubbles: true, cancelable: true, submitter }, G.SubmitEvent || Event)) return;
  const u = new URLp(attrGet(form, 'action') || PAGE.url, PAGE.url);
  // поля формы: имя и значение (без кнопок, файлов в urlencoded, неотмеченных флажков, отключённых полей)
  const pairs = [];
  for (const f of form.querySelectorAll('input[name],textarea[name],select[name]')) {
    const type = (attrGet(f, 'type') || '').toLowerCase(), name = attrGet(f, 'name');
    if (attrGet(f, 'disabled') != null || /^(submit|button|image|reset)$/.test(type)) continue;
    if (/^(checkbox|radio)$/.test(type) && !f.checked) continue;
    if (f[S.name] === 'select') { for (const o of f.querySelectorAll('option')) if (o.selected) pairs.push([name, o.value]); continue; }
    pairs.push([name, type === 'file' ? '' : f.value]);
  }
  if (submitter && attrGet(submitter, 'name')) pairs.push([attrGet(submitter, 'name'), submitter.value]);
  const method = (attrGet(form, 'method') || 'get').toLowerCase();
  if (method !== 'post') {
    const q = new URLSearchParams();
    for (const [k, v] of pairs) q.append(k, v);
    u.search = q.toString(); navigate(u.href, false); return;
  }
  const enctype = (attrGet(form, 'enctype') || '').toLowerCase();
  if (enctype === 'multipart/form-data') {
    // multipart без файлов: каждое поле отдельной частью, файл — пустая часть с пустым именем
    const b = '----rbForm' + Math.random().toString(16).slice(2);
    let body = '';
    for (const [k, v] of pairs) body += '--' + b + '\r\nContent-Disposition: form-data; name="' + String(k).replace(/"/g, '%22') + '"\r\n\r\n' + v + '\r\n';
    navigatePost(u.href, 'multipart/form-data; boundary=' + b, body + '--' + b + '--\r\n');
    return;
  }
  const q = new URLSearchParams();
  for (const [k, v] of pairs) q.append(k, v);
  navigatePost(u.href, 'application/x-www-form-urlencoded', q.toString());
}
function activate(el, x, y) {
  for (let a = el; a; a = a[S.parent]) {
    if (a[S.type] !== 1) continue;
    const name = a[S.name], type = (attrGet(a, 'type') || '').toLowerCase();
    if (attrGet(a, 'disabled') != null) return;
    // ссылка для скачивания (download) не открывает страницу; почта и телефон — тоже пропускаются в navigate
    if (name === 'a' && attrGet(a, 'href') != null) { if (attrGet(a, 'download') == null) navigate(new URLp(attrGet(a, 'href'), PAGE.url).href, false); return; }
    if (name === 'label') {
      const id = attrGet(a, 'for');
      const c = id ? document.getElementById(id) : a.querySelector('input,select,textarea,button');
      if (c && c !== el && fire(c, 'click', { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, button: 0, detail: 1 }, MouseEvent)) activate(c, x, y);
      return;
    }
    if (name === 'input' && type === 'checkbox') { a.checked = !a.checked; fire(a, 'input', { bubbles: true, composed: true }); fire(a, 'change', { bubbles: true }); return; }
    if (name === 'input' && type === 'radio') {
      if (!a.checked) {
        const nm = attrGet(a, 'name');
        if (nm) for (const r of (a.closest('form') || document).querySelectorAll('input')) if (r !== a && (attrGet(r, 'type') || '').toLowerCase() === 'radio' && attrGet(r, 'name') === nm) r.checked = false;
        a.checked = true; fire(a, 'input', { bubbles: true, composed: true }); fire(a, 'change', { bubbles: true });
      }
      return;
    }
    if ((name === 'input' && (type === 'submit' || type === 'image')) || (name === 'button' && type !== 'button' && type !== 'reset')) { submitForm(a.closest('form'), a); return; }
    if (name === 'input' || name === 'button' || name === 'select' || name === 'textarea') return;
  }
}
host.click = function (jid, x, y) {
  const el = jidEls[jid]; if (!el || !el[S.parent] && el !== document.documentElement) return 'нет элемента';
  const base = { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, screenX: x, screenY: y, pageX: x, pageY: y, button: 0, detail: 1 };
  const P = G.PointerEvent || MouseEvent;
  fire(el, 'pointerdown', Object.assign({ pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: 1 }, base), P);
  fire(el, 'mousedown', Object.assign({ buttons: 1 }, base), MouseEvent);
  try { if (typeof el.focus === 'function') el.focus(); } catch (e) { report(e); }
  fire(el, 'pointerup', Object.assign({ pointerId: 1, pointerType: 'mouse', isPrimary: true }, base), P);
  fire(el, 'mouseup', base, MouseEvent);
  const ok = fire(el, 'click', base, MouseEvent);
  if (ok) activate(el, x, y);
  return ok ? 'ok' : 'отменён';
};
// ввод с клавиатуры в элемент с фокусом: как в Chrome, на каждый знак keydown → keypress → beforeinput → (значение) → input → keyup
const keyCodes = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Delete: 46 };
function focused() { let a = document._active; while (a && a.shadowRoot && a.shadowRoot._active) a = a.shadowRoot._active; return a && a.isConnected ? a : document.body; }
function editable(el) { return el && (el[S.name] === 'textarea' || (el[S.name] === 'input' && !/^(button|submit|checkbox|radio|reset|file|image|hidden)$/i.test(attrGet(el, 'type') || ''))); }
function keyEv(el, type, key, extra) {
  const code = key.length === 1 ? (/[a-z]/i.test(key) ? 'Key' + key.toUpperCase() : /[0-9]/.test(key) ? 'Digit' + key : key === ' ' ? 'Space' : '') : key;
  const kc = key.length === 1 ? key.toUpperCase().charCodeAt(0) : keyCodes[key] || 0;
  return fire(el, type, Object.assign({ bubbles: true, cancelable: true, composed: true, view: G, key, code, keyCode: type === 'keypress' ? key.charCodeAt(0) : kc, which: type === 'keypress' ? key.charCodeAt(0) : kc, charCode: type === 'keypress' ? key.charCodeAt(0) : 0 }, extra || {}), G.KeyboardEvent);
}
// каретка и выделение поля: якорь (_ca) и место каретки (_cf); без них — конец значения
function caretOf(el) {
  const v = String(el.value || ''), n = v.length;
  const clamp = (x) => (typeof x === 'number' ? Math.min(Math.max(x, 0), n) : n);
  const f = clamp(el._cf), a = el._ca === undefined ? f : clamp(el._ca);
  return { v, a, f, s: Math.min(a, f), e: Math.max(a, f) };
}
function setCaret(el, a, f) { el._ca = a; el._cf = f; }
function edit(el, inputType, data) {
  if (!fire(el, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType, data }, G.InputEvent)) return;
  if (editable(el)) {
    // правка идёт в месте каретки или вместо выделения
    const c = caretOf(el);
    let s = c.s, e = c.e;
    if (s === e && inputType === 'deleteContentBackward') s = Math.max(0, s - 1);
    if (s === e && inputType === 'deleteContentForward') e = Math.min(c.v.length, e + 1);
    const ins = inputType === 'insertText' || inputType === 'insertLineBreak' ? data : '';
    el.value = c.v.slice(0, s) + ins + c.v.slice(e);
    setCaret(el, s + ins.length, s + ins.length);
  }
  else if (el.isContentEditable) { if (inputType === 'deleteContentBackward') el.textContent = el.textContent.slice(0, -1); else el.append(data); }
  else return;
  fire(el, 'input', { bubbles: true, composed: true, inputType, data }, G.InputEvent);
}
host.type = function (text) {
  for (const ch of String(text)) {
    const el = focused();
    // перенос строки (вставка из буфера): в textarea — перенос, в однострочном поле — ничего
    if (ch === '\n') { if (el[S.name] === 'textarea') edit(el, 'insertLineBreak', '\n'); continue; }
    if (keyEv(el, 'keydown', ch) && keyEv(el, 'keypress', ch)) edit(el, 'insertText', ch);
    keyEv(el, 'keyup', ch);
  }
  return 'ok';
};
// Tab: фокус на следующий элемент в порядке документа (поля, кнопки, ссылки)
function moveFocus(back) {
  const list = Array.from(document.querySelectorAll('input,select,textarea,button,a')).filter(x => attrGet(x, 'disabled') == null && (attrGet(x, 'type') || '').toLowerCase() !== 'hidden' && (x[S.name] !== 'a' || attrGet(x, 'href') != null));
  if (!list.length) return;
  const i = list.indexOf(focused());
  const next = list[back ? (i <= 0 ? list.length - 1 : i - 1) : (i + 1) % list.length];
  if (typeof next.focus === 'function') next.focus();
}
// стрелки, Home/End (с Shift — выделение): каретка в поле ввода
function moveCaret(el, name, shift) {
  const c = caretOf(el);
  let f = c.f;
  if (name === 'ArrowLeft') f = !shift && c.s !== c.e ? c.s : Math.max(0, f - 1);
  else if (name === 'ArrowRight') f = !shift && c.s !== c.e ? c.e : Math.min(c.v.length, f + 1);
  else if (name === 'Home') f = 0;
  else f = c.v.length;
  setCaret(el, shift ? c.a : f, f);
}
// щелчок по полю ставит каретку туда, куда указал щелчок (позицию измеряет окно, единицы UTF-16)
Object.defineProperty(G, '__rbCaret', { configurable: true, value: function (jid, pos) { const el = jidEls[jid]; if (el && editable(el)) setCaret(el, pos, pos); } });
// выбор пункта списка из окна (щелчком по меню): idx — номер пункта среди option; toggle — множественный выбор (пункт переключается)
Object.defineProperty(G, '__rbSelect', { configurable: true, value: function (jid, idx, toggle) {
  const el = jidEls[jid]; if (!el || el[S.name] !== 'select' || attrGet(el, 'disabled') != null) return 'нет списка';
  const opts = Array.from(el.querySelectorAll('option'));
  const o = opts[idx]; if (!o || attrGet(o, 'disabled') != null) return 'нет пункта';
  if (toggle) o.selected = !o.selected; else opts.forEach((x, j) => { x.selected = j === idx; });
  fire(el, 'input', { bubbles: true, composed: true }); fire(el, 'change', { bubbles: true });
  return 'ok';
} });
host.key = function (key) {
  const el = focused();
  // Shift+ перед именем клавиши — выделение; SelectAll — Cmd+A по полю
  const shift = key.startsWith('Shift+'), name = shift ? key.slice(6) : key;
  if (name === 'SelectAll') { if (editable(el)) setCaret(el, 0, caretOf(el).v.length); return 'ok'; }
  if (name === 'Space') {
    // пробел: щелчок по флажку, переключателю или кнопке, которая в фокусе
    keyEv(el, 'keydown', ' ');
    const tag = el[S.name], type = (attrGet(el, 'type') || '').toLowerCase();
    const btn = tag === 'button' || (tag === 'input' && /^(checkbox|radio|submit|button|reset|image)$/.test(type));
    if (btn && attrGet(el, 'disabled') == null && fire(el, 'click', { bubbles: true, cancelable: true, composed: true, view: G, detail: 1 }, MouseEvent)) activate(el, 0, 0);
    keyEv(el, 'keyup', ' ');
    return 'ok';
  }
  const ok = keyEv(el, 'keydown', name);
  if (ok && name === 'Backspace') edit(el, 'deleteContentBackward', null);
  if (ok && name === 'Delete') edit(el, 'deleteContentForward', null);
  if (ok && editable(el) && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(name)) moveCaret(el, name, shift);
  if (ok && name === 'Tab') moveFocus(shift);
  if (ok && (name === 'ArrowDown' || name === 'ArrowUp') && el[S.name] === 'select') {
    const i = el.selectedIndex + (name === 'ArrowDown' ? 1 : -1);
    if (i >= 0 && i < el.querySelectorAll('option').length) { el.selectedIndex = i; fire(el, 'input', { bubbles: true, composed: true }); fire(el, 'change', { bubbles: true }); }
  }
  if (ok && name === 'Enter') {
    keyEv(el, 'keypress', '\r');
    const tag = el[S.name], type = (attrGet(el, 'type') || '').toLowerCase();
    if (tag === 'textarea') edit(el, 'insertLineBreak', '\n');
    else if (tag === 'button' || (tag === 'input' && /^(submit|button|reset|image)$/.test(type))) {
      // Enter на кнопке — то же, что щелчок по ней
      if (fire(el, 'click', { bubbles: true, cancelable: true, composed: true, view: G, detail: 1 }, MouseEvent)) activate(el, 0, 0);
    } else if (editable(el) && tag === 'input') {
      // неявная отправка: Enter в поле формы отправляет форму
      const form = el.closest && el.closest('form');
      if (form) { fire(el, 'change', { bubbles: true }); submitForm(form, null); }
    }
  }
  keyEv(el, 'keyup', name);
  return ok ? 'ok' : 'отменён';
};
// наведение мыши: окно сообщает элемент под курсором; элемент и его предки получают data-hover (для :hover в css)
host.hover = function (jid, x, y) {
  const el = jidEls[jid]; if (!el) return 'нет элемента';
  const chain = []; for (let a = el; a; a = a[S.parent]) if (a[S.type] === 1) chain.push(a);
  const prev = hoverSet, now = new Set(chain); hoverSet = now;
  const base = { bubbles: true, cancelable: true, composed: true, view: G, clientX: x, clientY: y, screenX: x, screenY: y, pageX: x, pageY: y, buttons: 0 };
  const P = G.PointerEvent || MouseEvent;
  const oldTop = [...prev][0], newTop = chain[0];
  if (oldTop && oldTop !== newTop) { fire(oldTop, 'pointerout', base, P); fire(oldTop, 'mouseout', base, MouseEvent); }
  for (const a of prev) if (!now.has(a)) fire(a, 'mouseleave', Object.assign({}, base, { bubbles: false }), MouseEvent);
  if (newTop !== oldTop) { fire(newTop, 'pointerover', base, P); fire(newTop, 'mouseover', base, MouseEvent); }
  for (const a of chain.slice().reverse()) if (!prev.has(a)) fire(a, 'mouseenter', Object.assign({}, base, { bubbles: false }), MouseEvent);
  fire(newTop, 'mousemove', base, MouseEvent);
  return 'ok';
};
host.scrollTo = function (y) { G.scrollY = G.pageYOffset = y; fire(G, 'scroll'); fire(document, 'scroll', { bubbles: true }); };
})(__host);
delete globalThis.__host;
