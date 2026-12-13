// цикл a <-> b: функции видны до выполнения тела, let недоступен (ReferenceError)
import './_cy_a.mjs';
console.log('main');
