// Мост геометрии (этап 8A1, решение 8A0: синхронно). getBoundingClientRect берёт прямоугольник
// из настоящей раскладки окна. Нужны __rbGeo (хук в dom.js) и __layoutRect (только режим --serve);
// без них остаётся прежнее поведение dom.js.
(function () {
  if (typeof __rbGeo !== 'function' || typeof __layoutRect !== 'function') return;
  const old = Element.prototype.getBoundingClientRect;
  function rectOf(r) {
    const o = typeof DOMRect === 'function' ? Object.create(DOMRect.prototype) : {};
    o.x = r[0]; o.y = r[1]; o.width = r[2]; o.height = r[3];
    o.top = r[4]; o.left = r[5]; o.right = r[6]; o.bottom = r[7];
    return o;
  }
  Element.prototype.getBoundingClientRect = function getBoundingClientRect() {
    const g = __rbGeo(this);
    const r = g[0] < 0 ? null : __layoutRect(g[0], g[1]);
    return r === null ? old.call(this) : rectOf(r);
  };
})();
