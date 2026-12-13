// дыры массива читаются с Array.prototype; reduce видит изменения из колбэка; порядок length и fromIndex
Array.prototype[1] = "P";
var a = [0,,2];
console.log(a[1], 1 in a, a.hasOwnProperty(1));
var r = []; a.forEach(function(x,i){ r.push(i+":"+x) }); console.log(r.join());
console.log(a.map(x=>x+1).join(), a.indexOf("P"), a.reduce((p,c)=>p+c));
console.log(a.filter(()=>true).length, a.some(x=>x==="P"));
delete Array.prototype[1];
var arr = [1, 2, , 4, '5'];
console.log(arr.reduce(function(p,c){ arr[5]=6; arr[2]=3; return p+c }));
console.log([,,,].reduce(function(p,c){return p+c},0), [3,,5].reduceRight((p,c)=>p+"-"+c));
console.log([1,2,3].reduce((p,c,i,a)=>{a.length=2; return p+c}));
var log = [];
var o = {length:{valueOf(){log.push("len");return 3}}, 0:1, 1:2, 2:3};
Array.prototype.indexOf.call(o, 2, {valueOf(){log.push("from");return 0}});
Array.prototype.slice.call(o, {valueOf(){log.push("s");return 0}}, {valueOf(){log.push("e");return 2}});
console.log(log.join());
