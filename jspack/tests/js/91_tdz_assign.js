function t(f) { try { f(); console.log('no throw'); } catch (e) { console.log(e.constructor.name); } }
t(function() { for ([ x ] of [[]]) { } });
t(function() { for ([ ...x ] of [[]]) { } });
t(function() { for ({ x } of [{}]) { } });
t(function() { for ({ a: x } of [{}]) { } });
t(function() { [ x ] = []; });
t(function() { x = 1; });
t(function() { for (x of [1]) { } });
t(function() { ({ x } = {}); });
t(function() { x; });
t(function() { x = 1; });
t(function() { typeof x; });
t(function() { x++; });
t(function() { x += 1; });
t(function() { for (x of [1]) {} });
t(function() { for (x in {a:1}) {} });
let x;
