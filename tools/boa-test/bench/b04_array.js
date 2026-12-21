var t=Date.now(); var a=[]; for (var i=0;i<500000;i++) a.push((i*7919)%100003);
var b=a.map(function(x){return x*2}).filter(function(x){return x%3===0}); b.sort(function(x,y){return x-y});
var r=b.reduce(function(p,c){return p+c},0);
console.log('array ' + (Date.now()-t) + ' ' + r);
