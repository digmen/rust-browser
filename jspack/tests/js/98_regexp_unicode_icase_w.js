console.log(/\w/iu.test("ſ"), /\W/iu.test("ſ"), /\w/iu.test("K"), /\W/iu.test("K"), /[\w]/iu.test("ſ"), /[^\W]/iu.test("ſ"), /[\W]/iu.test("ſ"));
console.log(/\w/i.test("ſ"), /\w/u.test("ſ"), /[^\w]/iu.test("ſ"), /\b/iu.test("ſ"));
console.log(/[a-z]/iu.test("ſ"), /[a-z]/i.test("ſ"), /s/iu.test("ſ"), /ſ/iu.test("S"), /[^s]/iu.test("ſ"));
