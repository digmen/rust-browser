function* g(i){ yield i; yield i+1; } var a=[]; for (var i=0;i<1000;i++){ var it=g(i); it.next(); a.push(it); } console.log("held", a.length);
