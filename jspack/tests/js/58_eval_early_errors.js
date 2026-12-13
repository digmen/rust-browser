function t(s) { try { eval(s); console.log("ok:" + s); } catch (e) { console.log(e.name + ":" + s); } }
t("'use strict';function f(arguments){}");
t("function h(){'use strict'; var eval;}");
t("function h2(){'use strict'; eval = 3;}");
t("function h3(eval){'use strict';}");
t("function eval(){'use strict';}");
t("function h4(a,a){'use strict';}");
t("function h5(a=1){'use strict';}");
t("let z; var z");
t("let z2; let z2");
t("var q; var q; 5");
t("function ok(a,a){ return a }");
t("'use strict'; with (a) {}");
t("function g(){ return arguments.length } g(1,2)");
try { new Function(" ", "'use strict'; eval = 42;"); console.log("NF ok"); } catch (e) { console.log("NF " + e.name); }
try { Function("a", "a", "'use strict';"); console.log("NF2 ok"); } catch (e) { console.log("NF2 " + e.name); }
console.log(new Function("a", "b", "return a+b")(1, 2));
console.log((0, eval)("let y3 = 4; y3 * 2"));
