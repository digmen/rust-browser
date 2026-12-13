// объект, чей прототип — Proxy: запись в него проходит через ловушки set/get/has прокси (так Polymer в YouTube создаёт элементы)
var log = [];
var target = { a: 1 };
var handler = {
  get(t, k, r) { log.push('get ' + String(k)); return t[k]; },
  set(t, k, v, r) { log.push('set ' + String(k) + ' ' + (r === obj)); t[k] = v; return true; },
  has(t, k) { log.push('has ' + String(k)); return k in t; }
};
var proto = new Proxy(target, handler);
function W() {}
W.prototype = proto;
var obj = Reflect.construct(class { constructor() { this.x = 5; this.y = { z: 1 }; } }, [], W);
p(log.join('|'));
p(JSON.stringify(target));
p(Object.keys(obj).join(','));
p(obj.x);
p('a' in obj);
p(obj.a);
var o2 = Object.create(proto);
o2.q = 7;
p(JSON.stringify(target));
p(Object.keys(o2).join(','));
p(log.join('|'));
