// эталон вручную: Chrome (headless, снято 17.12), не node. Один и тот же файл гоняется в Chrome и в jsvm.
var FIX = '<div id="d1" class="a x" data-k="v1 w" lang="en-US"><p id="p1" class="x">t</p><p id="p2"></p><span id="s1" title="Ab Cd"><!-- c --></span><em id="e1"> </em><input id="i1" type="checkbox" checked><input id="i2" type="CHECKBOX" disabled><input id="i3" type="text" disabled><button id="bt1" disabled>x</button><div id="dv1" disabled>y</div><select id="sl"><option id="o1" selected>o</option></select><a id="a1" href="#q">l</a><a id="a2">n</a><div id="x.y" class="c:d"></div><i id="123"></i></div><ul id="ul1"><li id="l1" class="it">1</li><li id="l2" class="it sel">2</li><li id="l3">3</li><li id="l4" class="it">4</li></ul><div id="dw"><section id="sc1"><b id="bb">B</b></section></div><svg id="sv"><linearGradient id="lg"></linearGradient></svg>';
if (!document.documentElement) { var H = document.createElement('html'); document.appendChild(H); H.appendChild(document.createElement('body')); }
document.documentElement.setAttribute('id', 'root');
document.body.innerHTML = FIX;
document.body.setAttribute('id', 'b');
var CASES = [
  'div > p', '#d1 p + p', 'p ~ span', '.it ~ .it', '.sel + li', 'ul > li:first-child', 'li:last-child',
  'li:nth-child(2n+1)', 'li:nth-child(-n+2)', 'li:nth-last-child(1)', 'ul li:nth-child(2) ~ li',
  'li:nth-child(2 of .it)', 'li:nth-child(odd of .it)', 'li:nth-last-child(1 of .it)', 'li:nth-child(n of .sel)',
  'li:nth-child(foo)',
  '[data-k~=w]', '[data-k~="v1 w"]', '[class~=""]', '[title="ab cd" i]', '[title="ab cd" s]', '[title="Ab Cd" s]',
  '[type=CHECKBOX]', '[type="checkbox" s]', '[href="#q"]',
  '#x\\.y', '.c\\:d', '#\\31 23', 'DIV#d1', 'LI',
  ':is(.it, #p1) + li', ':where(.it, #l1)', 'li:not(#l1, .sel)', 'p:not(div > p)', 'p:not(ul > p)',
  'div:has(> p.x)', 'section:has(b)', 'section:has(> b)', 'div:has(+ ul)', 'li:has(~ li.sel)', 'li:has(.nomatch)',
  'div:has(> a + a)',
  'em:empty', 'span:empty', 'p:empty',
  ':checked', 'input:disabled', ':disabled', ':enabled',
  ':root', ':scope > body', '#d1 > :first-child', 'p:last-of-type',
  ':lang(en)', ':lang(en-us)', ':lang(fr)'
];
for (var i = 0; i < CASES.length; i++) {
  var s = CASES[i];
  try {
    var r = document.querySelectorAll(s), ids = [];
    for (var j = 0; j < r.length; j++) ids.push(r[j].id);
    console.log(s + ' => ' + (ids.length ? ids.join(',') : '-'));
  } catch (e) {
    console.log(s + ' => ERR');
  }
}
