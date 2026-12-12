t('basic', function () {
  var log = [];
  try { log.push('try'); throw new Error('e1'); } catch (e) { log.push('catch ' + e.message); } finally { log.push('finally'); }
  p(log);
});
t('finally-overrides-return', function () {
  function f() { try { return 'try'; } finally { console.log('f-finally'); } }
  function g() { try { return 'try'; } finally { return 'finally'; } }
  function h() { try { throw new Error('x'); } catch (e) { return 'catch'; } finally { console.log('h-finally'); } }
  function i() { try { throw new Error('x'); } finally { return 'swallowed'; } }
  p(f(), g(), h(), i());
});
t('return-value-evaluated-before-finally', function () {
  var x = 1;
  function f() { try { return x; } finally { x = 2; } }
  p(f(), x);
});
t('nested', function () {
  var log = [];
  try {
    try { throw new Error('inner'); } finally { log.push('inner-finally'); }
  } catch (e) { log.push('outer-catch ' + e.message); } finally { log.push('outer-finally'); }
  p(log);
});
t('rethrow', function () {
  try {
    try { throw new TypeError('t'); } catch (e) { throw new RangeError('r:' + e.message); }
  } catch (e2) { p(e2.name, e2.message); }
});
t('throw-non-error', function () {
  var r = [];
  [1, 'str', null, undefined, { a: 1 }, [1]].forEach(function (v) { try { throw v; } catch (e) { r.push(e); } });
  p(r);
});
t('catch-no-binding', function () {
  try { throw 1; } catch { p('no binding'); }
});
t('error-props', function () {
  var e = new Error('msg', { cause: 'why' });
  p(e.name, e.message, e.cause, typeof e.stack, e instanceof Error, String(e), Object.prototype.toString.call(e));
  p(Object.keys(e), e.hasOwnProperty('message'), 'stack' in e);
});
t('error-types', function () {
  var types = [Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError];
  p(types.map(function (T) { var e = new T('m'); return e.name + ':' + (e instanceof Error) + ':' + String(e); }));
  var ag = new AggregateError([new Error('a'), 1], 'multi');
  p(ag.name, ag.message, ag.errors.length);
});
t('runtime-errors-names', function () {
  var tests = [
    function () { null.x; }, function () { undefined.x = 1; }, function () { undefinedVariable; },
    function () { (void 0)(); }, function () { ({}).foo(); }, function () { new (function () {}.bind())(); (1)(); },
    function () { new Array(-1); }, function () { 'x'.repeat(-1); }, function () { (1).toFixed(101); },
    function () { decodeURIComponent('%'); }, function () { JSON.parse('{'); }, function () { 1n + 1; },
    function () { Symbol() + ''; }, function () { new 5; }, function () { ({}) instanceof 5; }, function () { 'a' in 'b'; },
    function () { Object.defineProperty(1, 'a', {}); }, function () { [].reduce(function () {}); }, function () { x = y + 1; let y; }
  ];
  p(tests.map(function (f) { try { f(); return 'no-throw'; } catch (e) { return e.name; } }));
});
t('finally-after-throw-in-catch', function () {
  var log = [];
  try { try { throw 1; } catch (e) { log.push('c'); throw 2; } finally { log.push('f'); } } catch (e) { log.push('outer' + e); }
  p(log);
});
t('loop-with-try', function () {
  var out = [];
  for (var i = 0; i < 4; i++) { try { if (i === 1) throw i; out.push('ok' + i); } catch (e) { out.push('err' + e); } finally { out.push('fin' + i); } }
  p(out);
});
t('error-in-callback-propagates', function () {
  try { [1, 2, 3].forEach(function (x) { if (x === 2) throw new Error('stop' + x); }); } catch (e) { p(e.message); }
});
t('stack-overflow', function () {
  function f() { return f() + 1; }
  try { f(); } catch (e) { p(e.name, e instanceof RangeError); }
});
t('error-toString-custom', function () {
  var e = new Error('m'); e.name = 'Custom';
  p(String(e), e + '');
  p(String(new Error('')), String(Object.assign(new Error('x'), { name: '' })));
});
