function mk(i){ function C(){ this.v=i; } C.prototype.get=function(){return this.v;}; return new C(); }
var s=0; for (var i=0;i<100000;i++) s+=mk(i).get(); console.log(s);
