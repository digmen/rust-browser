// Math: acosh/asinh/atanh, неизменяемые константы, Symbol.toStringTag
console.log(Math.acosh(1), Math.acosh(0.5), Math.asinh(0), Object.is(Math.asinh(-0), -0), Math.atanh(0), Math.atanh(1), Math.atanh(-1), Math.atanh(2));
console.log(Math.asinh(1).toFixed(10), Math.acosh(2).toFixed(10), Math.atanh(0.5).toFixed(10));
Math.PI = 3; console.log(Math.PI, delete Math.PI, Math.PI);
var d = Object.getOwnPropertyDescriptor(Math, "E"); console.log(d.writable, d.enumerable, d.configurable);
console.log(Object.prototype.toString.call(Math), Math[Symbol.toStringTag]);
d = Object.getOwnPropertyDescriptor(Math, Symbol.toStringTag); console.log(d.writable, d.enumerable, d.configurable);
Number.EPSILON = 1; console.log(Number.EPSILON === 1, Object.getOwnPropertyDescriptor(Number, "MAX_VALUE").writable);
