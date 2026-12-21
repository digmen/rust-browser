var t=Date.now(); var a=[]; for (var i=0;i<300000;i++){ a.push('item' + i + ':' + (i%97)); }
var s=a.join(','); var parts=s.split(','); var n=0; for (var i=0;i<parts.length;i++){ if (parts[i].indexOf('7')>=0) n++; n+=parts[i].charCodeAt(2); }
console.log('string ' + (Date.now()-t) + ' ' + n + ' ' + s.length);
