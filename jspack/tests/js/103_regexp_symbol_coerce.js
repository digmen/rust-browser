try { /./[Symbol.split]({toString(){throw new RangeError('a')}}); } catch(e){ p('split', e.name) }
try { /./[Symbol.split]('a', {valueOf(){throw new RangeError('a')}}); } catch(e){ p('split lim', e.name) }
try { /./[Symbol.search]({toString(){throw new RangeError('a')}}); } catch(e){ p('search', e.name) }
try { /./[Symbol.search](Symbol.search); } catch(e){ p('search sym', e.name) }
try { /./[Symbol.replace]('s', {toString(){throw new RangeError('a')}}); } catch(e){ p('rep', e.name) }
p(/./[Symbol.replace]('string', {valueOf(){throw 1}, toString(){return 'T'}}));
p(/./[Symbol.replace]('string', {toString(){return 'T'}}));
class C extends RegExp { get flags(){ throw new RangeError('f') } }
try { C.prototype[Symbol.split].call(new C('a'), 'b'); } catch(e){ p('flags', e.name) }
p(Object.getOwnPropertyDescriptor(RegExp.prototype,'flags').get.name, Object.getOwnPropertyDescriptor(RegExp.prototype,'source').get.name);
