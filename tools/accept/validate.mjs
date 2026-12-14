#!/usr/bin/env node
// Проверка корпуса сайтов (этап 5, задача 5C). Node 22, без зависимостей и без сборки Rust.
//
//   node tools/accept/validate.mjs [корень_корпуса=corpus]
//   код возврата: 0 всё в порядке, 1 есть ошибки, 2 неверные входные данные
//
// 1. Все описания страниц (corpus/tier0|tier1|tier2/*.json и записи corpus/fixtures/index.json) проверяются по
//    corpus/schema.json (то же подмножество draft-07, что в compare.mjs) и по дополнительным правилам:
//    имя = имя файла, ярус = папка, у fixture адрес указывает на существующий файл, у сайта это https/http-адрес,
//    у чужого сайта store = local_only, селекторы разбираются, фразы не повторяются.
// 2. Lint имитаторов corpus/fixtures/*.html: нет http(s):// и //хост, нет @import, нет внешних шрифтов и других
//    внешних ресурсов (url() только локальный или data:), нет анимаций, скрипты только inline и только в
//    явно разрешённом списке (проверка вставки узлов из JS).
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { dirname, join, resolve, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { validate } from './compare.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '..', '..');

/** Имитаторы, в которых разрешён ровно один inline-скрипт (без src). */
export const SCRIPT_ALLOWED = new Set(['feed-list']);
export const TIER_DIRS = ['tier0', 'tier1', 'tier2'];

// ---------------------------------------------------------------- описания страниц
function selectorProblems(sel) {
  // не полный разбор CSS: ловим пустые части, незакрытые скобки и кавычки
  const errs = [];
  if (!sel.trim()) errs.push('пустой селектор');
  let depth = 0, br = 0, q = null;
  for (const ch of sel) {
    if (q) { if (ch === q) q = null; continue; }
    if (ch === '"' || ch === "'") q = ch;
    else if (ch === '(') depth++;
    else if (ch === ')') depth--;
    else if (ch === '[') br++;
    else if (ch === ']') br--;
    if (depth < 0 || br < 0) break;
  }
  if (q || depth !== 0 || br !== 0) errs.push(`скобки или кавычки не закрыты в «${sel}»`);
  if (/(^|,)\s*(,|$)/.test(sel)) errs.push(`пустая часть списка в «${sel}»`);
  return errs;
}

export function checkSpec(spec, { file, folder, root = ROOT, schema }) {
  const errs = validate(spec, schema).map(e => e.replace(/^\$/, ''));
  if (errs.length) return errs;
  const e = [];
  if (file !== null && spec.name !== file) e.push(`name «${spec.name}» не равно имени файла «${file}»`);
  if (!/^[a-z0-9][a-z0-9-]*$/.test(spec.name)) e.push(`name «${spec.name}»: только a-z, 0-9 и дефис`);
  if (folder && spec.tier !== folder) e.push(`tier «${spec.tier}» не равен папке «${folder}»`);
  const kind = spec.kind || (spec.tier === 'fixture' ? 'fixture' : 'site');
  if (kind === 'fixture') {
    if (spec.tier !== 'fixture') e.push('kind=fixture требует tier=fixture');
    if (!/^corpus\/fixtures\/[a-z0-9-]+\.html$/.test(spec.url)) e.push(`url имитатора должен быть corpus/fixtures/<имя>.html, а не «${spec.url}»`);
    else if (!existsSync(join(root, spec.url))) e.push(`нет файла ${spec.url}`);
    if (spec.store !== 'git') e.push('имитатор хранится в git (store=git)');
    if (spec.network && spec.network.mode !== 'none') e.push('у имитатора сети нет (network.mode=none)');
  } else {
    if (spec.tier === 'fixture') e.push('сайт не может иметь tier=fixture');
    if (!/^https?:\/\/[^\s/]+\//.test(spec.url)) e.push(`url сайта должен быть адресом http(s)://хост/…, а не «${spec.url}»`);
    if (spec.store !== 'local_only') e.push('чужой сайт: store=local_only (снимки и эталоны в публичный git не кладём)');
  }
  const seen = new Set();
  for (const s of spec.check.selectors) {
    selectorProblems(s).forEach(x => e.push(`check.selectors: ${x}`));
    if (seen.has(s)) e.push(`check.selectors: повтор «${s}»`);
    seen.add(s);
    if (s.includes(';;')) e.push(`check.selectors: «;;» зарезервировано для chrome_ref.mjs (${s})`);
  }
  const ph = new Set();
  for (const p of spec.check.must_phrases) { if (ph.has(p)) e.push(`must_phrases: повтор «${p}»`); ph.add(p); }
  if (new Set(spec.check.focus).size !== spec.check.focus.length) e.push('check.focus: повторы');
  if (spec.ready.dom_quiet_ms > spec.ready.max_wait_ms || spec.ready.net_quiet_ms > spec.ready.max_wait_ms) e.push('ready: тишина длиннее максимума ожидания');
  return e;
}

export function loadSpecs(root = ROOT) {
  const out = [], problems = [];
  const schemaPath = join(root, 'corpus', 'schema.json');
  const schema = JSON.parse(readFileSync(schemaPath, 'utf8'));
  for (const dir of TIER_DIRS) {
    const d = join(root, 'corpus', dir);
    if (!existsSync(d)) continue;
    for (const f of readdirSync(d).filter(x => x.endsWith('.json')).sort()) {
      const label = `corpus/${dir}/${f}`;
      let spec;
      try { spec = JSON.parse(readFileSync(join(d, f), 'utf8')); } catch (err) { problems.push(`${label}: не JSON: ${err.message}`); continue; }
      out.push({ label, spec, errs: checkSpec(spec, { file: basename(f, '.json'), folder: dir, root, schema }) });
    }
  }
  const idx = join(root, 'corpus', 'fixtures', 'index.json');
  if (existsSync(idx)) {
    let arr;
    try { arr = JSON.parse(readFileSync(idx, 'utf8')); } catch (err) { problems.push(`corpus/fixtures/index.json: не JSON: ${err.message}`); arr = []; }
    if (!Array.isArray(arr)) { problems.push('corpus/fixtures/index.json: нужен массив записей'); arr = []; }
    arr.forEach((spec, i) => out.push({ label: `corpus/fixtures/index.json[${i}]${spec?.name ? ' ' + spec.name : ''}`, spec, errs: checkSpec(spec, { file: null, folder: null, root, schema }) }));
  }
  return { specs: out, problems };
}

// ---------------------------------------------------------------- lint имитаторов
export function lintFixture(name, html, root = ROOT, fixturesDir = join(root, 'corpus', 'fixtures')) {
  const e = [];
  const noComments = html.replace(/<!--[\s\S]*?-->/g, '');
  if (/https?:\/\//i.test(noComments)) e.push('есть «http://» или «https://»: внешних адресов быть не должно (в svg xmlns не нужен)');
  if (/(?:src|href|action|poster|data)\s*=\s*["']?\s*\/\//i.test(noComments) || /url\(\s*["']?\/\//i.test(noComments)) e.push('адрес без схемы вида //хост');
  if (/@import\b/i.test(noComments)) e.push('есть @import');
  if (/@keyframes|\banimation(-[a-z]+)?\s*:|\btransition(-[a-z]+)?\s*:/i.test(noComments)) e.push('есть анимации или transition: страница должна быть неподвижной');
  if (/<meta[^>]+http-equiv\s*=\s*["']?refresh/i.test(noComments)) e.push('meta refresh');
  if (!/<meta\s+charset\s*=\s*["']?utf-8/i.test(noComments)) e.push('нет <meta charset="utf-8">');
  if (!/<html[^>]*\blang\s*=/i.test(noComments)) e.push('у <html> нет lang');
  if (/<link\b/i.test(noComments)) e.push('есть <link>: стили только inline в <style>');
  for (const tag of ['iframe', 'object', 'embed', 'video', 'audio', 'source', 'frame', 'base']) {
    if (new RegExp(`<${tag}\\b`, 'i').test(noComments)) e.push(`есть <${tag}>`);
  }
  // атрибуты, которые тянут ресурсы: src у img/script/input и т.п. только data:
  for (const m of noComments.matchAll(/<(\w+)\b[^>]*?\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)) {
    const v = (m[2] ?? m[3] ?? m[4] ?? '').trim();
    if (m[1].toLowerCase() === 'script') e.push('<script src=…>: подключать скрипты нельзя');
    else if (!/^data:/i.test(v)) e.push(`<${m[1]} src="${v.slice(0, 40)}">: внешний ресурс (разрешён только data:)`);
  }
  for (const m of noComments.matchAll(/\shref\s*=\s*(?:"([^"]*)"|'([^']*)')/gi)) {
    const v = (m[1] ?? m[2] ?? '').trim();
    if (/^[a-z][a-z0-9+.-]*:/i.test(v) || v.startsWith('//')) e.push(`href «${v.slice(0, 40)}» со схемой`);
  }
  // CSS url(...): только локальные шрифты из layout/tests/fonts, data: или #фрагмент
  for (const m of noComments.matchAll(/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)/gi)) {
    const v = (m[1] ?? m[2] ?? m[3] ?? '').trim();
    if (v.startsWith('#') || /^data:/i.test(v)) continue;
    if (/^[a-z][a-z0-9+.-]*:/i.test(v) || v.startsWith('//')) { e.push(`url(${v.slice(0, 40)}) со схемой`); continue; }
    const target = resolve(fixturesDir, v);
    if (!/layout[\\/]tests[\\/]fonts[\\/][\w.-]+\.(ttf|otf|woff2?)$/i.test(target.replace(root, ''))) e.push(`url(${v}): локальные файлы только из layout/tests/fonts`);
    else if (!existsSync(target)) e.push(`url(${v}): файла нет`);
  }
  if (/fonts\.(googleapis|gstatic)|typekit|use\.fontawesome/i.test(noComments)) e.push('внешний шрифтовой сервис');
  // @font-face: у каждого src локальный, шрифт один из лежащих в репозитории
  for (const m of noComments.matchAll(/@font-face\s*\{([^}]*)\}/gi)) {
    if (!/src\s*:[^;}]*url\(/i.test(m[1])) e.push('@font-face без локального url()');
  }
  // скрипты
  const scripts = [...noComments.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)];
  if (scripts.length && !SCRIPT_ALLOWED.has(name)) e.push('есть <script>: в этом имитаторе скриптов быть не должно');
  if (SCRIPT_ALLOWED.has(name) && scripts.length !== 1) e.push(`в имитаторе со скриптом должен быть ровно один <script>, найдено ${scripts.length}`);
  if (/\son[a-z]+\s*=/i.test(noComments.replace(/<script[\s\S]*?<\/script>/gi, '')) && !SCRIPT_ALLOWED.has(name)) e.push('обработчики on…= в разметке');
  for (const s of scripts) if (/\b(fetch|XMLHttpRequest|WebSocket|import\s*\(|importScripts|setInterval|Math\.random|Date\.now|new Date)\b/.test(s[2])) e.push('скрипт использует сеть, таймеры, время или случайность: результат не воспроизводим');
  return e;
}

export function lintAll(root = ROOT) {
  const dir = join(root, 'corpus', 'fixtures');
  const res = [];
  if (!existsSync(dir)) return res;
  for (const f of readdirSync(dir).filter(x => x.endsWith('.html')).sort()) {
    const name = basename(f, '.html');
    res.push({ label: `corpus/fixtures/${f}`, name, errs: lintFixture(name, readFileSync(join(dir, f), 'utf8'), root, dir) });
  }
  return res;
}

// ---------------------------------------------------------------- командная строка
function main() {
  const root = process.argv[2] ? resolve(process.argv[2], '..') : ROOT;
  let bad = 0;
  const say = (ok, label, errs) => { console.log(`${ok ? 'ok    ' : 'ОШИБКА'} ${label}`); for (const x of errs) console.log('         - ' + x); if (!ok) bad++; };
  let specs, problems;
  try { ({ specs, problems } = loadSpecs(root)); } catch (err) { console.error('validate: ' + err.message); process.exit(2); }
  for (const p of problems) say(false, p, []);
  for (const s of specs) say(s.errs.length === 0, s.label, s.errs);
  const lints = lintAll(root);
  for (const l of lints) say(l.errs.length === 0, l.label, l.errs);
  const names = specs.map(s => s.spec?.name).filter(Boolean);
  const dup = names.filter((n, i) => names.indexOf(n) !== i);
  if (dup.length) say(false, 'повторяются имена', [...new Set(dup)]);
  // каждый имитатор описан в index.json и наоборот
  const described = new Set(specs.filter(s => s.spec?.tier === 'fixture').map(s => s.spec.name));
  for (const l of lints) if (!described.has(l.name)) say(false, `${l.label}: нет записи в corpus/fixtures/index.json`, []);
  for (const n of described) if (!lints.some(l => l.name === n)) say(false, `fixtures/index.json: запись «${n}» без файла .html`, []);
  const by = t => specs.filter(s => s.spec?.tier === t).length;
  console.log(`\nописаний: ярус 0 = ${by('tier0')}, ярус 1 = ${by('tier1')}, ярус 2 = ${by('tier2')}, имитаторов = ${by('fixture')} (файлов html ${lints.length}); ошибок: ${bad}`);
  process.exit(bad ? 1 : 0);
}
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
