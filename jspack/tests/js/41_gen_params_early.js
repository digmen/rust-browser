// параметры-образцы генераторов привязываются при вызове, не при первом next
function* g({a = (()=>{throw new Error('boom')})()}) {}
try { g({}); console.log('no throw'); } catch (e) { console.log('thrown', e.message) }
class C { *m([x]) { yield x; } }
try { new C().m(null); console.log('no throw'); } catch (e) { console.log('thrown', e.constructor.name) }
console.log([...new C().m([7])].join());
function* h([a, b] = [1, 2], {c = 3} = {}) { yield a + b + c; }
console.log([...h()].join(), [...h([10, 20], {c: 1})].join());
async function* ag({v}) { yield v; }
try { ag(null); console.log('no throw'); } catch (e) { console.log('thrown', e.constructor.name) }
(async () => { for await (const x of ag({v: 5})) console.log('ag', x); })();
var {} = {}; try { var {} = null; } catch (e) { console.log(e.constructor.name) }
