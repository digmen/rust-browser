// import() и import.meta
console.log('start');
console.log(typeof import.meta, Object.getPrototypeOf(import.meta), import.meta === import.meta, typeof import.meta.url);
import('./_counter.mjs').then(ns => { console.log(ns.name, ns.count); return import('./nonexistent.mjs'); })
  .then(() => console.log('нет ошибки'), e => console.log('ошибка загрузки'));
console.log('end');
