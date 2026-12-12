// эталон вручную: порядок фаз цикла событий браузера (HTML Standard: event loop, update the rendering); в node 22 нет rAF, наблюдателей и MessageChannel в таком виде
const log = [];
const L = s => log.push(s);
const el = document.createElement('div');
const img = document.createElement('img');

new MutationObserver(recs => { L('MO:' + recs.length + ':' + recs[0].type); Promise.resolve().then(() => L('MO.then')); }).observe(el, { attributes: true, childList: true });
const ro = new ResizeObserver(es => { L('RO:' + es.length + ':' + (es[0].target === el)); });
const io = new IntersectionObserver(es => { L('IO:' + es.length + ':' + typeof es[0].isIntersecting); });

L('start');
queueMicrotask(() => L('micro1'));
Promise.resolve().then(() => L('then1'));
el.setAttribute('a', '1');
el.setAttribute('b', '2');
queueMicrotask(() => L('micro2'));
const mc = new MessageChannel();
mc.port1.onmessage = e => L('msg' + e.data);
mc.port2.postMessage(1); mc.port2.postMessage(2);
requestAnimationFrame(t => {
  L('raf1:' + (typeof t));
  Promise.resolve().then(() => L('raf1.then'));
  requestAnimationFrame(() => L('raf-next-frame'));
  el.setAttribute('c', '3');
  L('raf1.end');
});
requestAnimationFrame(() => L('raf2'));
ro.observe(el); io.observe(img);
requestIdleCallback(d => L('idle:' + typeof d.timeRemaining() + ':' + d.didTimeout));
setTimeout(() => L('timeout'), 100);
L('sync-end');
setTimeout(() => {
  console.log(log.join('\n'));
}, 300);
