// super.x читает и пишет с получателем this
class A { get g() { return this.v; } set s(x) { this._s = x; } m() { return 'A.m:' + this.v; } static sm() { return 'sm:' + this.name; } static get sg() { return this.name; } }
class B extends A {
  constructor() { super(); this.v = 5; }
  t() { return [super.g, super.m(), (super.s = 7, this._s), (super.zz = 3, Object.prototype.hasOwnProperty.call(this, 'zz'))].join(); }
  static st() { return super.name + super.sm() + super.sg; }
  d() { try { delete super.x; } catch (e) { return e.name; } return 'nothrow'; }
  dk() { var n = 0; try { delete super[{ toString() { n++; return 'k'; } }]; } catch (e) { return e.name + n; } return 'nothrow'; }
  a() { return (() => super.m())(); }
  c() { super.v += 1; return this.v; }
  u() { super.q = 1; var r = [super.q++, ++super.q, super.q--, super.q]; return r.join() + ',' + this.q; }
  l() { super.a ||= 4; super.a &&= 6; super.b ??= 1; return [this.a, this.b].join(); }
  k() { return super['m'](); }
}
var b = new B();
p(b.t(), B.st(), b.d(), b.dk(), b.a(), b.c(), b.k());
p(b.u(), b.l());
var o = { __proto__: { get g() { return this.q; }, f() { return this.q; } }, q: 4, m() { return super.g + ',' + super.f(); }, w() { super.nn = 1; return Object.keys(this).join(); } };
p(o.m(), o.w());
var fr = { m() { super.x = 8; Object.freeze(fr); try { super.y = 9; } catch (e) { return 'T'; } return 'n'; } };
p(fr.m(), Object.keys(fr).join());
var oo = { m() { 'use strict'; Object.freeze(oo); try { super.y = 9; } catch (e) { return e.name; } return 'n'; } };
p(oo.m());
// класс без extends: база — Object.prototype и Function.prototype
class P { m() { return super.toString === Object.prototype.toString; } static s() { return super.call === Function.prototype.call; } f = () => super.hasOwnProperty('f'); }
p(new P().m(), P.s(), new P().f());
// база меняется на лету
class Q { static x() { return super.id; } }
Function.prototype.id = 'fid'; p(Q.x()); Object.setPrototypeOf(Q, { id: 'other' }); p(Q.x()); delete Function.prototype.id;
