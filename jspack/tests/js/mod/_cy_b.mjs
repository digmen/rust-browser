import { afn, aval } from './_cy_a.mjs';
export function bfn() { return 'bfn'; }
export const bval = 'bval';
console.log('b runs', afn());
try { console.log(aval); } catch (e) { console.log(e.constructor.name); }
