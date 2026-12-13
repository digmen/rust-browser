function j(m) { return m === null ? "null" : JSON.stringify(Array.from(m)); }
console.log(j(/(?<=(\d+)(\d+))$/.exec("1053")), j(/(?<=\1(a))b/.exec("aab")), j(/(?<=(a)\1)b/.exec("aab")));
console.log(j(/(?<=([abc])+)d/.exec("abcd")), j(/(?<=\b)[d-f]{3}/.exec("abc def")), j(/(?<=^abc)def/.exec("abcdef")));
console.log(j(/(?<=(b+))c/.exec("abbbbbbc")), j(/(?<=((?:a|b)+))c/.exec("abababc")), j(/(?<!abc)\w\w\w/.exec("abcdef")));
console.log(j(/(?<=\1(a))b/i.exec("aAb")), j(/(?<=(?=(\w))a)b/.exec("ab")), j(/(?<=a(?=b)b)c/.exec("abc")));
console.log(j(/(?<=\u{1f600})x/u.exec("\u{1f600}x")), j(/(?<=^.)x/u.exec("\u{1f600}x")), j(/(?<=[^a])x/u.exec("\u{1f600}x")));
console.log(j(/(?<=(?<a>\w){3})f/.exec("abcdef")), /(?<=(?<a>\w){3})f/.exec("abcdef").groups.a, j(/(?<!(^|[ab]))\w{2}/.exec("abcdef")));
console.log(j("abcdef".match(/(?<=(\w))(?<=(\w\w))d/)), j(/(?<=a+)b/.exec("aaab")), j(/(?<=(a)*)b/.exec("aab")));
