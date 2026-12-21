var t=Date.now(); var s=0; for (var i=0;i<20000000;i++){ s = (s + i*3 + (i&7)) % 1000003; }
console.log('loop20M ' + (Date.now()-t) + ' ' + s);
