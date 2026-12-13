// порядок выполнения зависимостей: сначала зависимости по порядку, один раз
import './_o1.mjs';
import './_o2.mjs';
import './_o1.mjs';
console.log('main');
