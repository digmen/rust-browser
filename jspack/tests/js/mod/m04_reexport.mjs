// export … from, export *, export * as
import { k, y, z, w, t, ns2 } from './_re.mjs';
import * as re from './_re.mjs';
console.log(k, y, z, w, t);
console.log(Object.keys(ns2).join());
console.log(Object.keys(re).join());
console.log('default' in re);
