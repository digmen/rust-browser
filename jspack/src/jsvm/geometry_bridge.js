// Мост геометрии (этап 8A1, решение 8A0: синхронно). getBoundingClientRect берёт прямоугольник
// из настоящей раскладки окна. Нужны __rbGeo (хук в dom.js) и __layoutRect (только режим --serve);
// без них остаётся прежнее поведение dom.js.
(function () {
  if (typeof __rbGeo !== 'function' || typeof __layoutRect !== 'function') return;
  // счётчики для замера (tools/geom_perf): rb — сколько раз спрошена геометрия, ser — сколько раз сериализован документ,
  // html — сколько раз html сменился с прошлого вызова (столько раз окно строит раскладку заново)
  const stat = { rb: 0, ser: 0, html: 0 };
  let lastHtml = null;
  const rbGeo = __rbGeo;
  Object.defineProperty(globalThis, '__geoStat', { configurable: true, value: stat });
  Object.defineProperty(globalThis, '__rbGeo', { configurable: true, value: function (el) {
    const g = rbGeo(el);
    stat.rb++;
    // строки сравниваются только после новой сериализации: сравнение всего документа на каждое чтение дорого
    if (stat.ser !== g[2]) { stat.ser = g[2]; if (g[1] !== lastHtml) { stat.html++; lastHtml = g[1]; } }
    return g;
  } });
  const old = Element.prototype.getBoundingClientRect;
  // окно отдаёт координаты на странице, а getBoundingClientRect — от окна: вычитаем прокрутку, кроме
  // закреплённых (бит 4) и элементов без коробки (бит 128)
  function rectOf(r) {
    const o = typeof DOMRect === 'function' ? Object.create(DOMRect.prototype) : {};
    const sy = r[14] & 132 ? 0 : (+globalThis.scrollY || 0);
    o.x = r[0]; o.y = r[1] - sy; o.width = r[2]; o.height = r[3];
    o.top = r[4] - sy; o.left = r[5]; o.right = r[6]; o.bottom = r[7] - sy;
    return o;
  }
  Element.prototype.getBoundingClientRect = function getBoundingClientRect() {
    const g = __rbGeo(this);
    const r = g[0] < 0 ? null : __layoutRect(g[0], g[1], g[2]);
    return r === null ? old.call(this) : rectOf(r);
  };
})();
