// эталон вручную: Prioritized Task Scheduling API (WICG/W3C scheduling-apis); в node 22 нет scheduler.postTask и TaskController
const out = [];
const wait = ms => new Promise(r => setTimeout(r, ms));
console.log(typeof scheduler, typeof scheduler.postTask, typeof scheduler.yield, typeof TaskController, typeof TaskSignal, typeof TaskPriorityChangeEvent);
(async () => {
  const ps = [];
  ps.push(scheduler.postTask(() => out.push('bg'), { priority: 'background' }));
  ps.push(scheduler.postTask(() => out.push('uv')));
  ps.push(scheduler.postTask(() => out.push('ub'), { priority: 'user-blocking' }));
  ps.push(scheduler.postTask(() => out.push('uv2'), { priority: 'user-visible' }));
  out.push('sync');
  await Promise.resolve(); out.push('micro');
  await Promise.all(ps);
  console.log(out.join(' '));

  console.log(await scheduler.postTask(() => 42), await scheduler.postTask(() => Promise.resolve('p')));
  try { await scheduler.postTask(() => { throw new RangeError('boom'); }); } catch (e) { console.log('ошибка:', e.name, e.message); }

  const c = new TaskController({ priority: 'background' });
  console.log(c.signal instanceof TaskSignal, c.signal instanceof AbortSignal, c.signal.priority, new TaskController().signal.priority);
  const changes = [];
  c.signal.addEventListener('prioritychange', e => changes.push(e.previousPriority + '>' + c.signal.priority + ':' + (e instanceof TaskPriorityChangeEvent)));
  const o2 = [];
  const a = scheduler.postTask(() => o2.push('follows-controller'), { signal: c.signal });
  const b = scheduler.postTask(() => o2.push('normal'));
  c.setPriority('user-blocking');
  c.setPriority('user-blocking');
  await Promise.all([a, b]);
  console.log(o2.join(' '), changes.join(','));

  const c2 = new TaskController();
  const p2 = scheduler.postTask(() => out.push('never'), { signal: c2.signal });
  c2.abort();
  try { await p2; } catch (e) { console.log('отмена:', e.name); }
  const c3 = new TaskController();
  const p3 = scheduler.postTask(() => 1, { signal: c3.signal, delay: 50 });
  c3.abort('причина');
  try { await p3; } catch (e) { console.log('отмена с причиной:', e); }
  console.log(c3.signal.aborted, c3.signal.reason);
  try { await scheduler.postTask(() => 1, { signal: AbortSignal.abort() }); } catch (e) { console.log('уже отменён:', e.name); }

  const t0 = performance.now();
  await scheduler.postTask(() => 0, { delay: 100 });
  console.log('задержка:', performance.now() - t0 >= 100);
  const o3 = [];
  const d1 = scheduler.postTask(() => o3.push('delayed-ub'), { delay: 20, priority: 'user-blocking' });
  const d2 = scheduler.postTask(() => o3.push('now-bg'), { priority: 'background' });
  await Promise.all([d1, d2]);
  console.log(o3.join(' '));

  const o4 = [];
  const y = (async () => { o4.push('before'); await scheduler.yield(); o4.push('after-yield'); })();
  scheduler.postTask(() => o4.push('bg'), { priority: 'background' });
  await y; await wait(5);
  console.log(o4.join(' '));

  try { await scheduler.postTask(() => {}, { priority: 'urgent' }); } catch (e) { console.log(e.name); }
  try { new TaskController({ priority: 'urgent' }); } catch (e) { console.log(e.name); }
  try { await scheduler.postTask(1); } catch (e) { console.log(e.name); }
  const any = TaskSignal.any([c2.signal], { priority: 'background' });
  console.log(any.priority, any.aborted);
})();
