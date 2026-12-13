import data from './_data.json' with { type: 'json' };
console.log(data.name, data.list.length, data.nested.k);
const d2 = await import('./_data.json', { with: { type: 'json' } });
console.log(d2.default === data, Object.keys(d2).join());
