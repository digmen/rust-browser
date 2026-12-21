class P { constructor(x,y){this.x=x;this.y=y;} add(o){ return new P(this.x+o.x, this.y+o.y); } len(){ return this.x*this.x+this.y*this.y; } }
var t=Date.now(); var p=new P(0,0), d=new P(1,2), s=0;
for (var i=0;i<2000000;i++){ p=p.add(d); s=(s+p.len())%1000003; }
console.log('class2M ' + (Date.now()-t) + ' ' + s);
