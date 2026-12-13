// эталон вручную: одинаковые имена групп в разных ветках есть в node 23+, в node 22 их нет
var m = /(?:(?<x>a)|(?<x>b))\k<x>/.exec('bb');
p(m[0], m[1], m[2], m.groups.x, Object.getPrototypeOf(m.groups) === null);
p(/(?<x>a)|(?<x>b)/.exec('b').groups.x);
p('ab'.replace(/(?<x>a)|(?<x>b)/g, '[$<x>]'));
try { new RegExp('(?<a>x)(?<a>y)'); p('no'); } catch (e) { p(e.name); }
try { new RegExp('(?<a>x)|(?<a>y)(?<a>z)'); p('no'); } catch (e) { p(e.name); }
try { new RegExp('(?:(?<a>x)|y)(?<a>z)'); p('no'); } catch (e) { p(e.name); }
p(/(?<ab>x)/.exec('x').groups.ab);
p(/(?<\u{61}b>x)/.exec('x').groups.ab);
p(/(?<$\u{1d7da}>x)/.exec('x').groups['$\u{1d7da}']);
p(/(?<a𝟚>x)/.exec('x').groups['a\u{1d7da}']);
p(/(?<a>x)\k<a>/.test('xx'));
try { new RegExp('(?<\u{1f98a}>x)'); p('no'); } catch (e) { p(e.name); }
try { new RegExp('(?<1a>x)'); p('no'); } catch (e) { p(e.name); }
try { new RegExp('(?<a-b>x)'); p('no'); } catch (e) { p(e.name); }
var g = /(?<__proto__>.)/.exec('a').groups;
p(g.__proto__, Object.getPrototypeOf(g));
p(/(?<a>.)/d.exec('x').indices.groups.a.join());
p(/(?:(?<z>a)|(?<z>b)|(?<z>c))/d.exec('c').indices.groups.z.join());
