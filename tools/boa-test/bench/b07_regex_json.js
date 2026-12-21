var t=Date.now(); var re=/(\d+)-([a-z]+)@(\w+)\.com/; var n=0;
for (var i=0;i<200000;i++){ var m=re.exec('id ' + i + '-user@host' + (i%10) + '.com tail'); if (m) n+=m[1].length+m[3].length; }
var arr=[]; for (var i=0;i<30000;i++) arr.push({id:i,name:'name'+i,tags:['a','b',i%5],nested:{x:i,y:[1,2,3]}});
var js=JSON.stringify(arr); var back=JSON.parse(js);
console.log('regexjson ' + (Date.now()-t) + ' ' + n + ' ' + js.length + ' ' + back.length);
