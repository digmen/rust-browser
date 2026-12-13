// живые итераторы Map/Set, проверка получателя, протокол конструктора
function t(name, f) { try { console.log(name, f()); } catch (e) { console.log(name, 'ERR', e.constructor.name); } }

t('live-add', () => { const s = new Set([1]); let n = 0; for (const x of s) { if (x < 5) s.add(x + 1); n++; } return n; });
t('live-delete', () => { const m = new Map([[1,1],[2,2],[3,3]]); const r = []; for (const [k] of m) { r.push(k); if (k === 1) m.delete(2); } return r.join(); });
t('readd', () => { const s = new Set([1,2]); const r = []; for (const x of s) { r.push(x); if (r.length < 5 && x === 1) { s.delete(1); s.add(1); } } return r.join(); });
t('clear-iter', () => { const s = new Set([1,2,3]); const it = s.values(); it.next(); s.clear(); s.add(9); return it.next().value; });
t('done-stays', () => { const s = new Set([1]); const it = s.values(); it.next(); it.next(); s.add(2); return it.next().done; });
t('forEach-add', () => { const m = new Map([[1,1]]); let n = 0; m.forEach((v, k) => { if (k < 4) m.set(k + 1, 0); n++; }); return n; });
t('compact', () => { const s = new Set(); for (let i = 0; i < 100; i++) s.add(i); const it = s.values(); for (let i = 0; i < 50; i++) it.next(); for (let i = 0; i < 40; i++) s.delete(i); return it.next().value; });

t('brand-set-on-map', () => Set.prototype.add.call(new Map(), 1));
t('brand-map-on-set', () => Map.prototype.get.call(new Set(), 1));
t('brand-weak-on-map', () => WeakMap.prototype.get.call(new Map(), {}));
t('brand-size', () => Object.getOwnPropertyDescriptor(Map.prototype, 'size').get.call(new Set()));
t('brand-iter', () => Map.prototype.keys.call(new Set()));
t('iter-next-bad', () => new Map().keys().next.call({}));

t('adder-notcallable', () => { const o = Map.prototype.set; Map.prototype.set = 1; try { return new Map([[1,2]]); } finally { Map.prototype.set = o; } });
t('adder-count', () => { const o = Set.prototype.add; let n = 0; Set.prototype.add = function (v) { n++; return o.call(this, v); }; try { new Set([1,2,3]); return n; } finally { Set.prototype.add = o; } });
t('entry-nonobj', () => new Map([1]));
t('close-on-fail', () => { let closed = 0; const it = { [Symbol.iterator]() { return { next() { return { value: 1, done: false }; }, return() { closed++; return {}; } }; } }; try { new Map(it); } catch (e) {} return closed; });
t('lazy-infinite', () => { let i = 0; const it = { [Symbol.iterator]() { return { next() { i++; if (i > 3) throw new RangeError('x'); return { value: [i, i], done: false }; } }; } }; return new Map(it); });

t('tag-map', () => Object.prototype.toString.call(new Map()));
t('tag-set', () => Object.prototype.toString.call(new Set()));
t('tag-weakmap', () => Object.prototype.toString.call(new WeakMap()));
t('tag-weakset', () => Object.prototype.toString.call(new WeakSet()));
t('tag-mapiter', () => Object.prototype.toString.call(new Map().keys()));
t('tag-setiter', () => Object.prototype.toString.call(new Set().values()));
t('weak-proto', () => Object.getPrototypeOf(WeakMap.prototype) === Map.prototype);
t('weak-sym', () => { const w = new WeakMap(); const s = Symbol('a'); w.set(s, 1); return w.get(s); });
t('weak-regsym', () => new WeakSet().add(Symbol.for('a')));
t('weak-wellknown', () => new WeakSet().add(Symbol.iterator) instanceof WeakSet);
t('weak-prim', () => new WeakMap().set(1, 1));
