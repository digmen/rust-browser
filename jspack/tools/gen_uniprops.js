// Генератор таблиц Юникода для \p{...}: node tools/gen_uniprops.js <scripts.txt> <sc_aliases.json> > src/uniprops.bin
// Таблицы берутся из node (ICU), версия Юникода печатается в stderr. Формат записи: u32 длина тела, ключи через \n, 0, число диапазонов, диапазоны (varint: длина-1, зазор).
const fs = require('fs');
const scripts = fs.readFileSync(process.argv[2], 'utf8').split('\n').filter(Boolean);
const scAl = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const extra = { Beria_Erfe: 'Berf', Cypro_Minoan: 'Cpmn', Garay: 'Gara', Gurung_Khema: 'Gukh', Kawi: 'Kawi', Kirat_Rai: 'Krai', Nag_Mundari: 'Nagm', Ol_Onal: 'Onao', Old_Uyghur: 'Ougr', Sidetic: 'Sidt', Sunuwar: 'Sunu', Tai_Yo: 'Tayo', Tangsa: 'Tnsa', Todhri: 'Todr', Tolong_Siki: 'Tols', Toto: 'Toto', Tulu_Tigalari: 'Tutg', Vithkuqi: 'Vith' };
const gc = { C: ['C', 'Other'], Cc: ['Cc', 'Control', 'cntrl'], Cf: ['Cf', 'Format'], Cn: ['Cn', 'Unassigned'], Co: ['Co', 'Private_Use'], Cs: ['Cs', 'Surrogate'], L: ['L', 'Letter'], LC: ['LC', 'Cased_Letter'], Ll: ['Ll', 'Lowercase_Letter'], Lm: ['Lm', 'Modifier_Letter'], Lo: ['Lo', 'Other_Letter'], Lt: ['Lt', 'Titlecase_Letter'], Lu: ['Lu', 'Uppercase_Letter'], M: ['M', 'Mark', 'Combining_Mark'], Mc: ['Mc', 'Spacing_Mark'], Me: ['Me', 'Enclosing_Mark'], Mn: ['Mn', 'Nonspacing_Mark'], N: ['N', 'Number'], Nd: ['Nd', 'Decimal_Number', 'digit'], Nl: ['Nl', 'Letter_Number'], No: ['No', 'Other_Number'], P: ['P', 'Punctuation', 'punct'], Pc: ['Pc', 'Connector_Punctuation'], Pd: ['Pd', 'Dash_Punctuation'], Pe: ['Pe', 'Close_Punctuation'], Pf: ['Pf', 'Final_Punctuation'], Pi: ['Pi', 'Initial_Punctuation'], Po: ['Po', 'Other_Punctuation'], Ps: ['Ps', 'Open_Punctuation'], S: ['S', 'Symbol'], Sc: ['Sc', 'Currency_Symbol'], Sk: ['Sk', 'Modifier_Symbol'], Sm: ['Sm', 'Math_Symbol'], So: ['So', 'Other_Symbol'], Z: ['Z', 'Separator'], Zl: ['Zl', 'Line_Separator'], Zp: ['Zp', 'Paragraph_Separator'], Zs: ['Zs', 'Space_Separator'] };
const bin = 'ASCII ASCII_Hex_Digit|AHex Alphabetic|Alpha Any Assigned Bidi_Control|Bidi_C Bidi_Mirrored|Bidi_M Case_Ignorable|CI Cased Changes_When_Casefolded|CWCF Changes_When_Casemapped|CWCM Changes_When_Lowercased|CWL Changes_When_NFKC_Casefolded|CWKCF Changes_When_Titlecased|CWT Changes_When_Uppercased|CWU Dash Default_Ignorable_Code_Point|DI Deprecated|Dep Diacritic|Dia Emoji Emoji_Component|EComp Emoji_Modifier|EMod Emoji_Modifier_Base|EBase Emoji_Presentation|EPres Extended_Pictographic|ExtPict Extender|Ext Grapheme_Base|Gr_Base Grapheme_Extend|Gr_Ext Hex_Digit|Hex IDS_Binary_Operator|IDSB IDS_Trinary_Operator|IDST ID_Continue|IDC ID_Start|IDS Ideographic|Ideo Join_Control|Join_C Logical_Order_Exception|LOE Lowercase|Lower Math Noncharacter_Code_Point|NChar Pattern_Syntax|Pat_Syn Pattern_White_Space|Pat_WS Quotation_Mark|QMark Radical Regional_Indicator|RI Sentence_Terminal|STerm Soft_Dotted|SD Terminal_Punctuation|Term Unified_Ideograph|UIdeo Uppercase|Upper Variation_Selector|VS White_Space|space XID_Continue|XIDC XID_Start|XIDS'.split(' ').map(x => x.split('|'));
// строка из всех знаков кроме суррогатов; суррогаты проверяются отдельно
const parts = [];
for (let a = 0; a < 0x110000; a += 0x4000) { const cps = []; for (let c = a; c < Math.min(a + 0x4000, 0x110000); c++) if (c < 0xD800 || c > 0xDFFF) cps.push(c); parts.push(String.fromCodePoint(...cps)); }
const big = parts.join('');
function ranges(expr) {
  const re = new RegExp('(?:' + expr + ')+', 'gu'); const out = [];
  for (const m of big.matchAll(re)) { const c0 = big.codePointAt(m.index); const n = [...m[0]].length; out.push([c0, c0 + n - 1]); }
  const sr = new RegExp('^(?:' + expr + ')$', 'u'); let st = -1;
  for (let c = 0xD800; c <= 0xE000; c++) { const hit = c <= 0xDFFF && sr.test(String.fromCharCode(c)); if (hit && st < 0) st = c; if (!hit && st >= 0) { out.push([st, c - 1]); st = -1; } }
  // слияние соседних диапазонов (…D7FF и D800…)
  out.sort((a, b) => a[0] - b[0]); const m = [];
  for (const r of out) { const l = m[m.length - 1]; if (l && l[1] + 1 === r[0]) l[1] = r[1]; else m.push(r.slice()); }
  return m;
}
const recs = []; // [keys, ranges]
const key = r => r.map(x => x.join('-')).join(',');
for (const [k, names] of Object.entries(gc)) recs.push([names.map(n => 'gc:' + n), ranges('\\p{gc=' + k + '}')]);
for (const names of bin) recs.push([names.map(n => 'b:' + n), ranges('\\p{' + names[0] + '}')]);
for (const s of scripts) {
  const names = [...new Set([s, ...(scAl[s] || []), ...(extra[s] ? [extra[s]] : [])])];
  const sc = ranges('\\p{sc=' + s + '}'), scx = ranges('\\p{scx=' + s + '}');
  if (key(sc) === key(scx)) recs.push([names.map(n => 'sc:' + n).concat(names.map(n => 'scx:' + n)), sc]);
  else { recs.push([names.map(n => 'sc:' + n), sc]); recs.push([names.map(n => 'scx:' + n), scx]); }
}
function vi(o, n) { while (n >= 128) { o.push((n & 127) | 128); n = Math.floor(n / 128); } o.push(n); }
const out = [];
for (const [keys, rs] of recs) {
  const body = []; for (const b of Buffer.from(keys.join('\n'), 'utf8')) body.push(b); body.push(0);
  vi(body, rs.length); let prev = 0;
  for (const [a, b] of rs) { vi(body, a - prev); vi(body, b - a); prev = b + 1; }
  const h = Buffer.alloc(4); h.writeUInt32LE(body.length); out.push(h, Buffer.from(body));
}
process.stdout.write(Buffer.concat(out));
console.error('Unicode', process.versions.unicode, 'записей', recs.length);
