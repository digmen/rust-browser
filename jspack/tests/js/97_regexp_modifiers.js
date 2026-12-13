// эталон вручную: в node 22 нет модификаторов групп RegExp (?i:...); ожидание по тексту предложения ES2025
console.log(/(?i:a)b/.test("Ab"), /(?i:a)b/.test("AB"), /(?-i:a)b/i.test("aB"), /(?-i:a)b/i.test("AB"));
console.log(/(?s:.)/.test("\n"), /(?-s:.)/s.test("\n"), /a(?m:^b)/.test("a\nb"), /(?m:^b)/.test("a\nb"), /(?-m:^b)/m.test("a\nb"));
console.log(/(?i:a|b)c/.test("Bc"), /(?i:a|b)c/.test("BC"), /(?i:(a))\1/.test("aA"), /(?i:a)+b/.test("aAb"));
console.log(/(?i:\u212a)/u.test("k"), /(?ims:a.)/.test("A\n"));
for (const p of ["(?ii:a)","(?-:a)","(?i-i:a)","(?i)","(?x:a)","(?i-:a)","(?-i-m:a)","(?i:","(?-:a)"]) { try { new RegExp(p); console.log(p, "ok"); } catch (e) { console.log(p, e.name); } }
console.log(/(?i:a)/.exec("xA").index, "aAbB".replace(/(?i:a)/g, "-"));
