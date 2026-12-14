#!/usr/bin/env node
// Проверка страниц b_*.html (L1, часть B): без скриптов, внешних ресурсов, анимаций; один шрифт; контейнер 800x600.
// Запуск: node tests/px/L1/lint_b.mjs   (без зависимостей, без сборки)
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const files = readdirSync(HERE).filter(f => /^b_.+\.html$/.test(f)).sort();
let bad = 0;
const fail = (f, m) => { console.log(`FAIL ${f}: ${m}`); bad++; };

for (const f of files) {
  const s = readFileSync(join(HERE, f), 'utf8');
  if (!/^<!DOCTYPE html>/i.test(s)) fail(f, 'нет <!DOCTYPE html>');
  if (/<script/i.test(s)) fail(f, 'есть <script>');
  if (/\son[a-z]+\s*=/i.test(s)) fail(f, 'есть обработчик on*=');
  if (/<(link|iframe|object|embed|video|audio|canvas|form|input)\b/i.test(s)) fail(f, 'запрещённый тег');
  if (/@import|@font-face|@keyframes/i.test(s)) fail(f, '@import / @font-face / @keyframes');
  if (/\b(animation|transition)\s*[:-]/i.test(s)) fail(f, 'есть animation/transition');
  if (/(?:https?:)?\/\/[a-z0-9]/i.test(s.replace(/data:image\/png;base64,[A-Za-z0-9+/=]+/g, ''))) fail(f, 'внешний адрес (http/https/протокольно-относительный)');
  // src= и url(...) только data:image/png
  for (const m of s.matchAll(/\bsrc\s*=\s*"([^"]*)"/gi)) if (!m[1].startsWith('data:image/png;base64,')) fail(f, `src не data:image/png: ${m[1].slice(0, 40)}`);
  for (const m of s.matchAll(/url\(\s*([^)]*)\)/gi)) if (!m[1].startsWith('data:image/png;base64,')) fail(f, `url() не data:image/png: ${m[1].slice(0, 40)}`);
  if (/<img\b/i.test(s) || /url\(/i.test(s)) {
    for (const m of s.matchAll(/data:image\/png;base64,([A-Za-z0-9+/=]+)/g)) if (m[1].length > 4000) fail(f, `data-картинка велика (${m[1].length} знаков)`);
  }
  // шрифт: только Roboto, sans-serif (атрибут font-family в svg тоже)
  for (const m of s.matchAll(/font-family\s*[:=]\s*"?([^;}"]+)/gi)) if (!/^\s*Roboto\s*,\s*sans-serif\s*$/.test(m[1])) fail(f, `font-family не «Roboto, sans-serif»: ${m[1].trim()}`);
  if (!/body\{[^}]*font-family:Roboto,sans-serif/.test(s)) fail(f, 'у body нет font-family:Roboto,sans-serif');
  // контейнер 800x600 на белом фоне
  if (!/#c\{[^}]*width:800px;height:600px[^}]*background:#fff/.test(s)) fail(f, 'нет контейнера #c 800x600 на белом фоне');
  if (!/<div id="c">/.test(s)) fail(f, 'нет <div id="c">');
  if (!/html,body\{[^}]*background:#fff/.test(s)) fail(f, 'фон страницы не белый');
}
const names = new Set(files);
if (names.size !== files.length) { console.log('FAIL: повторяющиеся имена'); bad++; }
console.log(`${files.length} страниц b_*.html, нарушений: ${bad}`);
process.exit(bad ? 1 : 0);
