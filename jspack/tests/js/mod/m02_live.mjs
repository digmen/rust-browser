// живые привязки: импорт видит изменения у экспортёра; запись в импорт запрещена
import { count, inc, name as nm } from './_counter.mjs';
import def, { list } from './_counter.mjs';
console.log(count, nm);
inc(); inc();
console.log(count);
try { count = 10; } catch (e) { console.log(e.constructor.name); }
console.log(count);
console.log(def(), list.length);
console.log(typeof count);
const g = () => count;
inc();
console.log(g());
