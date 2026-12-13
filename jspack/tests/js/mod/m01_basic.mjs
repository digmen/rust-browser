// модуль без зависимостей: this не определён, строгий режим, объявления экспорта
export const a = 1;
export let b = 2;
export var c = 3;
export function f() { return 'f'; }
export class K { m() { return 'K.m'; } }
export { a as alias };
console.log(typeof this);
console.log(a, b, c, f(), new K().m());
try { undeclared = 5; console.log('нет ошибки'); } catch (e) { console.log(e.constructor.name); }
(function () { console.log(this === undefined); })();
console.log(typeof module, typeof require);
