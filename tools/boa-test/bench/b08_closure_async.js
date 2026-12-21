function mk(i){ return function(x){ return x+i; }; }
var t=Date.now(); var fs=[]; for (var i=0;i<100000;i++) fs.push(mk(i));
var s=0; for (var k=0;k<20;k++) for (var i=0;i<fs.length;i++) s=(s+fs[i](k))%1000003;
var cnt=0; function* g(n){ for (var i=0;i<n;i++) yield i; } for (var v of g(300000)) cnt+=v%7;
var p=Promise.resolve(0); for (var i=0;i<100000;i++) p=p.then(function(v){return v+1});
p.then(function(v){ console.log('closure_gen_promise ' + (Date.now()-t) + ' ' + s + ' ' + cnt + ' ' + v); });
