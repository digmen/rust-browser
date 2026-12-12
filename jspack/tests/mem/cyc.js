function outer(i){ function inner(){ return i; } return inner(); }
var s=0; for (var i=0;i<300000;i++) s+=outer(i); console.log(s);
