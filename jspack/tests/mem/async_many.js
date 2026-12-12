var n=0; async function f(i){ await null; n++; return i; } var ps=[]; for (var i=0;i<20000;i++) ps.push(f(i)); Promise.all(ps).then(function(){ console.log("done", n); });
