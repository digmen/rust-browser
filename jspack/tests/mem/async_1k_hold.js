var rs=[]; async function f(i){ await new Promise(function(r){ rs.push(r); }); return i; } var ps=[]; for (var i=0;i<1000;i++) ps.push(f(i)); console.log("held", rs.length);
