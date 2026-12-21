function fib(n){ return n < 2 ? n : fib(n-1) + fib(n-2); }
var t=Date.now(); var r=fib(30); console.log('fib30 ' + (Date.now()-t) + ' ' + r);
