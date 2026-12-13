function mkit(retfn) { var it = { next() { return {done:false, value: undefined}; }, return: retfn }; var o = {}; o[Symbol.iterator] = () => it; return o; }
function* g(o) { for ([ {} = yield ] of [o]) { } }
function t(name, retfn) { var it = g(mkit(retfn)); it.next(); try { console.log(name, JSON.stringify(it.return(7))); } catch (e) { console.log(name, 'threw', e instanceof TypeError ? 'TypeError' : e); } }
t('ok', () => ({}));
t('null', () => null);
t('err', () => { throw 'E'; });
function f1(o) { for (var x of o) { return 5; } }
function t2(name, retfn) { try { console.log(name, f1(mkit(retfn))); } catch (e) { console.log(name, 'threw', e instanceof TypeError ? 'TypeError' : e); } }
t2('ok', () => ({})); t2('null', () => null); t2('err', () => { throw 'E'; });
function f2(o) { for (var x of o) { break; } return 1; }
function t3(name, retfn) { try { console.log(name, f2(mkit(retfn))); } catch (e) { console.log(name, 'threw', e instanceof TypeError ? 'TypeError' : e); } }
t3('ok', () => ({})); t3('null', () => null); t3('err', () => { throw 'E'; });
function f3(o) { for (var x of o) { throw 'T'; } }
function t4(name, retfn) { try { f3(mkit(retfn)) } catch (e) { console.log(name, 'threw', e instanceof TypeError ? 'TypeError' : e); } }
t4('ok', () => ({})); t4('null', () => null); t4('err', () => { throw 'E'; });
function mk(log) { var it = { next() { log.push("n"); return {done:false, value:1}; }, return() { log.push("r"); return {}; } }; var o = {}; o[Symbol.iterator] = () => it; return o; }
var l = [];
L: do { for (var x of mk(l)) { continue L; } } while (false); console.log(l.join());
l = []; M: { for (var x of mk(l)) { for (var y of mk(l)) { break M; } } } console.log(l.join());
l = []; N: for (var i = 0; i < 2; i++) { for (var x of mk(l)) { for (var y of mk(l)) { continue N; } } } console.log(l.join());
l = []; for (var x of mk(l)) { for (var y of mk(l)) { break; } break; } console.log(l.join());
