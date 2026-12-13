// yield без значения и yield undefined в async-генераторе; static-член с именем prototype
async function* a(){ var q = yield; console.log('a q', q); return q; }
var it = a(); it.next().then(r => console.log('a1', JSON.stringify(r)));
it.next(5).then(r => console.log('a2', JSON.stringify(r)));
async function* b(){ return { ...yield, y: 1, ...yield yield }; }
var ib = b(); ib.next(); ib.next({x: 42}); ib.next({x: 'lol'});
ib.next({y: 39}).then(r => console.log('b', JSON.stringify(r)));
async function* c(){ yield undefined; yield void 0; }
var ic = c(); ic.next().then(r => console.log('c1', JSON.stringify(r))); ic.next().then(r => console.log('c2', JSON.stringify(r))); ic.next().then(r => console.log('c3', JSON.stringify(r)));
var x = 'prototype';
try { class C1 { static [x] = 42; } console.log('нет ошибки 1'); } catch (e) { console.log(e.constructor.name); }
try { class C2 { static [x]; } console.log('нет ошибки 2'); } catch (e) { console.log(e.constructor.name); }
try { class C3 { static [x]() {} } console.log('нет ошибки 3'); } catch (e) { console.log(e.constructor.name); }
try { class C4 { static get [x]() { return 1; } } console.log('нет ошибки 4'); } catch (e) { console.log(e.constructor.name); }
class C5 { [x]() { return 7; } }
console.log(new C5().prototype ? 'p' : new C5()[x]());
