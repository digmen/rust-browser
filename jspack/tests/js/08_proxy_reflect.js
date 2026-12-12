t('get-set-has', function () {
  var log = [];
  var p1 = new Proxy({ a: 1 }, {
    get: function (t, k, r) { log.push('get ' + String(k)); return Reflect.get(t, k, r); },
    set: function (t, k, v, r) { log.push('set ' + k + '=' + v); return Reflect.set(t, k, v, r); },
    has: function (t, k) { log.push('has ' + k); return k in t; },
    deleteProperty: function (t, k) { log.push('del ' + k); return delete t[k]; }
  });
  p1.a; p1.b = 2; 'a' in p1; delete p1.a;
  p(log, Object.keys(p1));
});
t('default-values', function () {
  var d = new Proxy({}, { get: function (t, k) { return k in t ? t[k] : 'default:' + k; } });
  d.x = 1;
  p(d.x, d.y);
});
t('validation', function () {
  var v = new Proxy({}, { set: function (t, k, val) { if (typeof val !== 'number') throw new TypeError('num only'); t[k] = val; return true; } });
  v.n = 5;
  try { v.s = 'x'; } catch (e) { p(e.name, e.message); }
  p(v.n);
});
t('ownKeys', function () {
  var pr = new Proxy({ a: 1, b: 2, _c: 3 }, { ownKeys: function (t) { return Reflect.ownKeys(t).filter(function (k) { return k[0] !== '_'; }); } });
  p(Object.keys(pr), JSON.stringify(pr));
});
t('apply-construct', function () {
  var f = new Proxy(function (a, b) { return a + b; }, {
    apply: function (t, th, args) { return t.apply(th, args) * 10; },
    construct: function (t, args) { return { made: args }; }
  });
  p(f(1, 2), new f(7, 8));
});
t('function-proxy-typeof', function () {
  p(typeof new Proxy(function () {}, {}), typeof new Proxy({}, {}), Array.isArray(new Proxy([], {})));
});
t('revocable', function () {
  var r = Proxy.revocable({ a: 1 }, {});
  p(r.proxy.a);
  r.revoke();
  try { r.proxy.a; } catch (e) { p(e.name); }
});
t('reflect-basics', function () {
  var o = { a: 1 };
  p(Reflect.has(o, 'a'), Reflect.ownKeys({ b: 1, [Symbol.for('s')]: 2 }).length, Reflect.getPrototypeOf(o) === Object.prototype);
  p(Reflect.defineProperty(o, 'c', { value: 3 }), o.c, Reflect.deleteProperty(o, 'a'), Reflect.apply(Math.max, null, [1, 9, 3]));
  p(Reflect.construct(Date, [2020, 1, 1]) instanceof Date, Reflect.getOwnPropertyDescriptor(o, 'c').writable);
  p(Reflect.set(Object.freeze({ k: 1 }), 'k', 2));
});
t('getter-receiver', function () {
  var base = { get who() { return this.name; } };
  var d = Object.create(base); d.name = 'derived';
  p(Reflect.get(base, 'who', d));
});
t('proxy-array-push', function () {
  var log = [];
  var arr = new Proxy([], { set: function (t, k, v) { log.push(k); t[k] = v; return true; } });
  arr.push('a', 'b');
  p(log, arr.length);
});
t('proxy-in-prototype', function () {
  var proto = new Proxy({}, { get: function (t, k, r) { return typeof k === 'string' ? 'P:' + k : undefined; } });
  var o = Object.create(proto);
  o.own = 1;
  p(o.own, o.missing);
});
