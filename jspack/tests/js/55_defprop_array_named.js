// defineProperty на массиве: именованные свойства с признаками, delete, аксессоры, length; __defineGetter__ и родня
var r = [];
function t(n, f) { try { r.push(n + ":" + f()); } catch (e) { r.push(n + ":" + e.name); } }
t("named", function () { var a = []; Object.defineProperty(a, "p", { value: 1 }); return JSON.stringify(Object.getOwnPropertyDescriptor(a, "p")); });
t("named-ro", function () { var a = []; Object.defineProperty(a, "p", { value: 1 }); a.p = 2; return a.p; });
t("named-del", function () { var a = []; Object.defineProperty(a, "p", { value: 1, configurable: true, writable: true }); a.p = 5; var d = delete a.p; return d + "," + a.p + "," + ("p" in a); });
t("named-nodel", function () { var a = []; Object.defineProperty(a, "p", { value: 1 }); return (delete a.p) + "," + a.p; });
t("named-enum", function () { var a = [1]; Object.defineProperty(a, "p", { value: 1 }); a.q = 2; return Object.keys(a).join(); });
t("acc", function () { var a = []; var log = 0; Object.defineProperty(a, "p", { get: function () { return 7; }, set: function (v) { log = v; }, configurable: true }); a.p = 9; return a.p + "," + log; });
t("acc-generic", function () { var a = []; Object.defineProperty(a, "0", { get: function () { return 11; }, configurable: true }); Object.defineProperty(a, "0", { enumerable: true }); return JSON.stringify(Object.getOwnPropertyDescriptor(a, "0")) + a[0]; });
t("len-nonconf", function () { var a = [0, 1]; Object.defineProperty(a, "1", { value: 1, configurable: false }); try { Object.defineProperty(a, "length", { value: 0 }); } catch (e) { return e.name + a.length; } return "no"; });
t("len-set", function () { var a = [0, 1, 2]; Object.defineProperty(a, "1", { value: 1, configurable: false }); a.length = 0; return a.length; });
t("len-ro", function () { var a = [1, 2]; Object.defineProperty(a, "length", { writable: false }); a.length = 0; return a.length + JSON.stringify(Object.getOwnPropertyDescriptor(a, "length")); });
t("len-acc", function () { return Object.defineProperty([], "length", { get: function () { return 1; } }); });
t("defprops-null", function () { return Object.defineProperties({}, null); });
t("defprops-undef", function () { return Object.defineProperties(undefined, {}); });
t("lookup", function () { var o = { get a() { return 1; } }; return o.__lookupGetter__("a")() + "," + typeof o.__lookupSetter__("a") + "," + typeof Object.create(o).__lookupGetter__("a"); });
t("defget", function () { var o = {}; o.__defineGetter__("a", function () { return 7; }); o.__defineSetter__("b", function (v) { this.c = v; }); o.b = 4; return o.a + "," + o.c + "," + Object.keys(o).join(); });
t("defget-bad", function () { ({}).__defineGetter__("a", 1); });
t("str-names", function () { return Object.getOwnPropertyNames(new String("ab")).join() + "|" + Object.getOwnPropertyNames("ab").join() + "|" + Reflect.ownKeys(new String("ab")).join(); });
t("str-entries", function () { return JSON.stringify(Object.entries("ab")) + JSON.stringify(Object.keys("ab")) + JSON.stringify(Object.values("ab")); });
t("str-desc", function () { return JSON.stringify(Object.getOwnPropertyDescriptor(new String("ab"), "length")) + JSON.stringify(Object.getOwnPropertyDescriptor("ab", 1)); });
t("tolocale", function () { return Object.prototype.toLocaleString.call(5) + "," + ({ toString: function () { return "z"; } }).toLocaleString(); });
console.log(r.join("\n"));
