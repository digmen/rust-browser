var wm=new WeakMap(), ws=new WeakSet(); var n=0;
for (var i=0;i<300000;i++){ var k={i:i}; wm.set(k,{v:i}); ws.add(k); n++; } console.log(n);
