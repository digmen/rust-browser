function mk(log, nullret) {
  var it = { next() { log.push('n'); return {done:false, value:undefined}; }, return() { log.push('r'); return nullret ? null : {}; } };
  var o = {}; o[Symbol.iterator] = () => it; return o;
}
var l = [];
var x; [x] = mk(l); console.log(l.join());
l = []; try { [ {}.a.b ] = mk(l) } catch (e) { console.log(e.constructor.name) } console.log(l.join());
l = []; try { [ x = (() => { throw new Error('t') })() ] = [undefined]; } catch(e) { console.log('ok') }
l = []; try { [x] = mk(l, true); } catch (e) { console.log(e.constructor.name) } console.log(l.join());
function* g() { var l2 = []; try { [ {} = yield ] = mk(l2); } finally { console.log('fin', l2.join()); } }
var it = g(); it.next(); console.log(JSON.stringify(it.return(5)));
function* g2() { var l2 = []; try { var [ {} = yield ] = mk(l2); } finally { console.log('fin', l2.join()); } }
it = g2(); it.next(); console.log(JSON.stringify(it.return(5)));
l = []; try { [ {}.a.b ] = mk(l, true) } catch (e) { console.log(e.constructor.name) } console.log(l.join());
l=[]; var [y] = mk(l); console.log(l.join());
l=[]; var [] = mk(l); console.log(l.join());
l=[]; [,] = mk(l); console.log(l.join());
(function () {
var nextCount = 0, returnCount = 0;
var iterator = { next() { nextCount++; return {done:false, value: undefined}; }, return() { returnCount++; return {}; } };
var iterable = {}; iterable[Symbol.iterator] = function() { return iterator; };
function* g() { var counter = 0; for ([ {} = yield ] of [iterable]) { counter += 1; } }
var iter = g(); iter.next();
console.log(nextCount, returnCount);
var r = iter.return(777); console.log(nextCount, returnCount, JSON.stringify(r));
})();
