var a=[]; function mk(i){ return function(){ return i; }; } for (var i=0;i<100000;i++) a.push(mk(i)); console.log(a.length, a[5]());
