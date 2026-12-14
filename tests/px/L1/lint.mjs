#!/usr/bin/env node
// Проверка микро-страниц L1: в a_*.html (b_*.html проверяет lint_b.mjs) нет скриптов, внешних ссылок, @import,
// анимаций и переходов; шрифт только Roboto, sans-serif; есть контейнер #c 800x600 и белый фон.
// Node 22, без зависимостей:  node tests/px/L1/lint.mjs
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const rules = [
  ['<script', /<script/i],
  ['inline-обработчик on*=', /\son[a-z]+\s*=/i],
  ['http(s):// ссылка', /https?:\/\//i],
  ['@import', /@import/i],
  ['animation', /animation/i],
  ['transition', /transition/i],
  ['@keyframes', /@keyframes/i],
  ['url(...)', /url\s*\(/i],
  ['<link>', /<link\b/i],
  ['<img>/<iframe>/<video>/<svg>', /<(img|iframe|video|audio|object|embed|svg)\b/i],
];
const files = readdirSync(HERE).filter(f => /^a_.*\.html$/.test(f)).sort();
let bad = 0;
for (const f of files) {
  const src = readFileSync(join(HERE, f), 'utf8');
  const errs = [];
  for (const [name, re] of rules) if (re.test(src)) errs.push(name);
  for (const m of src.matchAll(/font-family\s*:\s*([^;}]*)/gi)) if (!/^\s*Roboto\s*,\s*sans-serif\s*$/i.test(m[1])) errs.push(`font-family: ${m[1].trim()}`);
  if (!/font-family\s*:\s*Roboto\s*,\s*sans-serif/i.test(src)) errs.push('нет font-family: Roboto, sans-serif');
  if (!/id="c"/.test(src) || !/#c\{[^}]*width:800px[^}]*height:600px/.test(src)) errs.push('нет контейнера #c 800x600');
  if (!/background:#fff/.test(src)) errs.push('фон не белый');
  if (errs.length) { bad++; console.log(`ПЛОХО ${f}: ${errs.join('; ')}`); }
}
console.log(`${files.length} файлов, с замечаниями ${bad}`);
process.exit(bad ? 1 : 0);
