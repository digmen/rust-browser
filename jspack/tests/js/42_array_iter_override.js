var o = Array.prototype[Symbol.iterator];
Array.prototype[Symbol.iterator] = function*(){ yield 1; yield 2; yield 42; };
var [a,b,c] = [1,2,3]; console.log(a,b,c);
console.log([...[7,8]].join());
for (var x of [9]) console.log(x);
Array.prototype[Symbol.iterator] = o;
var [d,e] = [1,2]; console.log(d,e, [...[3,4]].join());
