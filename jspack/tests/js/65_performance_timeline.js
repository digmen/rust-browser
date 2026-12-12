const ent = e => e.entryType + ':' + e.name + ':' + (e.startTime >= 0) + ':' + (e.duration >= 0) + ':' + JSON.stringify(e.detail);
console.log(typeof PerformanceObserver, typeof PerformanceMark, typeof PerformanceMeasure, typeof PerformanceEntry);
const got = [];
const obs = new PerformanceObserver((list, o) => { got.push('cb:' + list.getEntries().map(e => e.entryType + '/' + e.name).join(',') + ':' + (o === obs)); });
obs.observe({ entryTypes: ['mark', 'measure'] });
const m1 = performance.mark('a');
console.log(m1 instanceof PerformanceMark, m1 instanceof PerformanceEntry, m1.entryType, m1.name, m1.duration, JSON.stringify(m1.detail));
const m2 = performance.mark('b', { detail: { x: 1 }, startTime: 5000 });
console.log(m2.startTime, JSON.stringify(m2.detail));
const me = performance.measure('a-b', 'a', 'b');
console.log(me instanceof PerformanceMeasure, me.entryType, me.name, me.duration > 4000, JSON.stringify(me.detail));
const me2 = performance.measure('opts', { start: 'a', duration: 10, detail: 'd' });
console.log(Math.round(me2.duration), me2.detail);
const me3 = performance.measure('from-b', 'b');
console.log(me3.startTime, me3.duration >= 0);
console.log(performance.getEntriesByType('mark').map(ent).join(' | '));
console.log(performance.getEntriesByType('measure').map(e => e.name).join(','));
console.log(performance.getEntriesByName('a').length, performance.getEntriesByName('a', 'measure').length);
console.log(JSON.stringify(m2.toJSON()));
console.log(obs.takeRecords().length);
performance.mark('c');
performance.clearMarks('a');
console.log(performance.getEntriesByType('mark').map(e => e.name).join(','));
performance.clearMeasures();
console.log(performance.getEntriesByType('measure').length);
try { performance.measure('bad', 'no-such-mark'); } catch (e) { console.log('нет метки:', e.name); }
try { obs.observe({ type: 'mark' }); } catch (e) { console.log(e.name); }
try { new PerformanceObserver(); } catch (e) { console.log(e.name); }
try { new PerformanceObserver(() => {}).observe({}); } catch (e) { console.log(e.name); }
try { new PerformanceObserver(() => {}).observe({ type: 'mark', entryTypes: ['mark'] }); } catch (e) { console.log(e.name); }
const o2 = new PerformanceObserver(list => { got.push('o2:' + list.getEntriesByType('mark').map(e => e.name).join(',') + ':' + list.getEntries().length); });
o2.observe({ type: 'mark', buffered: true });
console.log('sync done', got.length);
setTimeout(() => {
  for (const g of got) console.log(g);
  obs.disconnect(); performance.mark('after');
  setTimeout(() => console.log(got.length), 5);
}, 10);
