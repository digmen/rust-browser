function t(re, s) { return re.test(s); }
console.log(t(/^[\p{L}--[a-z]]+$/v, "ABC"), t(/^[\p{L}--[a-z]]+$/v, "aBC"), t(/^[\w&&\d]+$/v, "123"), t(/^[\w&&\d]+$/v, "12a"));
console.log(t(/^[[a-c][x-z]]+$/v, "axcz"), t(/^[[a-c][x-z]]+$/v, "ab1"), t(/^[^[a-c]]+$/v, "xyz"), t(/^[^[a-c]]+$/v, "xya"));
console.log(t(/^[\q{abc|d}]$/v, "abc"), t(/^[\q{abc|d}]$/v, "d"), t(/^[\q{abc|d}]$/v, "ab"), t(/^[\q{}a]$/v, ""), "xabcd".match(/[\q{abc|ab|a}]/v)[0]);
console.log(t(/^[\q{abc|d}--\q{d}]+$/v, "abc"), t(/^[\q{abc|d}--\q{abc}]$/v, "abc"), t(/^[\q{ab|c}&&\q{ab}]$/v, "ab"), t(/^[\q{ab|c}&&\q{ab}]$/v, "c"));
console.log(t(/^\p{RGI_Emoji}$/v, "\u{1F600}"), t(/^\p{RGI_Emoji}$/v, "\u{1F468}‍\u{1F469}‍\u{1F467}"), t(/^\p{Emoji_Keycap_Sequence}$/v, "1️⃣"), t(/^\p{RGI_Emoji_Flag_Sequence}$/v, "\u{1F1EF}\u{1F1F5}"), t(/^\p{RGI_Emoji_Flag_Sequence}$/v, "\u{1F1EF}\u{1F1EF}"));
console.log(t(/^[\p{Emoji_Keycap_Sequence}a]+$/v, "a1️⃣a"), t(/^[\&\-\!]+$/v, "&-!"), t(/^[\p{ASCII}--\p{L}--\d]+$/v, "!@#"), t(/^[\p{ASCII}--\p{L}--\d]+$/v, "!a"));
for (const p of ["[a-z--b]", "[ab&&c]", "[a&&b--c]", "[(]", "[a&&&b]", "[a--b&&c]", "[^\\q{ab}]", "[\\q{ab]", "[a--]", "[a&&]", "[||]", "[a-]", "\\P{RGI_Emoji}", "[\\P{RGI_Emoji}]", "[a&b]", "[&&]", "[a!!b]", "[a-z-]"]) {
  try { new RegExp(p, "v"); console.log(p, "ok"); } catch (e) { console.log(p, e.name); }
}
