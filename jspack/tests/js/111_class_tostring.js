// Function.prototype.toString у класса возвращает его исходный текст (YouTube проверяет /\bclass\b/ на class{}.toString())
p(/\bclass\b/.test(class{}.toString()));
p(String(class{}));
class A { constructor() { this.x = 1; } m() { return 2; } }
p(A.toString());
var B = class Named extends A {
  static s = 5;
  get g() { return 1; }
};
p(B.toString());
p(String(class extends A { }));
function mk(c) { return c.toString(); }
p(mk(class   Q  { #priv = 1;  }));
p(Function.prototype.toString.call(A) === A.toString());
p(`${class Z{}}`);
p("" + class { static { } });
function outer() { return class In { f() { return '}'; } }; }
p(outer().toString());
