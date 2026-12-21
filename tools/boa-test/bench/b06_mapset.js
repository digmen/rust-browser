var t=Date.now(); var m=new Map(), st=new Set(); for (var i=0;i<400000;i++){ m.set('k'+i,i); st.add(i*3); }
var n=0; for (var i=0;i<400000;i++){ if (m.has('k'+(i*2))) n+=m.get('k'+(i*2)); if (st.has(i)) n++; }
var o={}; for (var i=0;i<200000;i++){ o['p'+i]=i; } for (var k in o){ n+=o[k]; }
console.log('mapset ' + (Date.now()-t) + ' ' + n);
