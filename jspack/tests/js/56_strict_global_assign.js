(function () {
"use strict";
function t(n, f) { try { console.log(n + ":" + f()); } catch (e) { console.log(n + ":" + e.name); } }
t("undeclared", function () { undeclared1 = 5; return typeof undeclared1; });
Object.defineProperty(globalThis, "x", { configurable: true, get() { delete globalThis.x; return 2; } });
t("compound-deleted", function () { x ^= 3; return "no"; });
Object.defineProperty(globalThis, "y", { configurable: true, get() { delete globalThis.y; return 2; } });
t("update-deleted", function () { y++; return "no"; });
globalThis.z = 1;
t("existing", function () { z += 4; return z; });
globalThis.w = 3;
t("declared", function () { w *= 2; return w; });
})();
