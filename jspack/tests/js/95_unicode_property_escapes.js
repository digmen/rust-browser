// \p{...}: общая категория, скрипты, двоичные свойства, алиасы и недопустимые имена
function t(re, s) { return re.test(s); }
console.log(t(/^\p{Script=Greek}+$/u, 'αβγ'), t(/\p{sc=Grek}/u, 'a'), t(/\p{Script=Latin}/u, 'a'));
console.log(t(/^\p{Lu}+$/u, 'ABC'), t(/^\p{Uppercase_Letter}$/u, 'a'), t(/^\p{gc=Ll}$/u, 'a'), t(/^\P{L}$/u, '1'));
console.log(t(/^\p{Nd}$/u, '٣'), t(/^\p{digit}$/u, '5'), t(/^\p{Alphabetic}$/u, 'я'), t(/^\p{Alpha}$/u, '1'));
console.log(t(/^\p{Script_Extensions=Latin}$/u, 'é'), t(/^\p{scx=Hira}$/u, 'あ'), t(/^\p{Emoji}$/u, '😀'), t(/^\p{ASCII}$/u, 'é'));
console.log(t(/^[\p{Lu}\p{Nd}]+$/u, 'A1B2'), t(/^[^\p{L}]$/u, 'x'), t(/\p{Any}/u, '\u{10ffff}'), t(/^\p{Assigned}$/u, '͸'));
console.log(t(/^\p{White_Space}$/u, '　'), t(/^\p{XID_Start}$/u, '_'), t(/^\p{ID_Continue}$/u, '_'));
var bad = ['\\p{Greek}', '\\p{Script}', '\\p{Script=}', '\\p{ASCII=Yes}', '\\p{lu}', '\\p{Block=Basic_Latin}', '\\p{InGreek}', '\\p{IsScript=Greek}', '\\p{^Lu}', '\\p{}', '\\p{Lu', '\\p'];
for (var i = 0; i < bad.length; i++) { try { new RegExp(bad[i], 'u'); console.log('ok', bad[i]); } catch (e) { console.log(e instanceof SyntaxError ? 'SyntaxError' : 'other'); } }
console.log(/\p{L}/.test('p{L}'), /\p{L}/.test('a'));
