import { v } from './_tla_dep.mjs';
console.log('main', v);
const r = await new Promise(res => setTimeout(() => res('t'), 5));
console.log('after', r);
for await (const x of [Promise.resolve(1), 2]) console.log('fa', x);
try { await Promise.reject(new Error('boom')); } catch (e) { console.log('caught', e.message); }
export const z = await 42;
const ns = await import('./_tla_dep.mjs');
console.log(ns.v, z, typeof ns.w);
