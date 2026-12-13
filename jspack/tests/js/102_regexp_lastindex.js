var r = /a/g;
r.lastIndex = { valueOf: function () { p('vo'); return 1; } };
p(r.exec('aa').index, r.lastIndex);
r.lastIndex = '1'; p(typeof r.lastIndex, r.test('aa'), r.lastIndex);
r.lastIndex = -5; p(r.lastIndex, r.test('a'), r.lastIndex);
r.lastIndex = 10; p(r.test('a'), r.lastIndex);
var n = /a/; n.lastIndex = { valueOf: function () { p('vo2'); return 3; } };
p(n.test('a'), n.lastIndex.constructor === Object);
var y = /c/y;
Object.defineProperty(y, 'lastIndex', { writable: false });
try { y.exec('abc'); p('no'); } catch (e) { p(e.constructor === TypeError); }
var d = Object.getOwnPropertyDescriptor(y, 'lastIndex'); p(d.writable, d.enumerable, d.configurable, d.value);
try { 'use strict'; y.lastIndex = 2; p('quiet', y.lastIndex); } catch (e) { p('thr'); }
var g = /a/g; g.lastIndex = 1; Object.freeze(g);
try { g.exec('aaa'); p('no'); } catch (e) { p(e.constructor === TypeError, g.lastIndex); }
var t = /a/; t.lastIndex = { valueOf: function () { throw new RangeError('x'); } };
try { t.exec('a'); p('no'); } catch (e) { p(e.constructor === RangeError); }
try { /a/.test({ toString: function () { throw new SyntaxError('s'); } }); } catch (e) { p(e.constructor === SyntaxError); }
p(/b/.test({ toString: function () { return 'abc'; } }));
