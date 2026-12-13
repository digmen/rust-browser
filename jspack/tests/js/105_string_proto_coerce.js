// строки: приведение аргументов, Symbol, this без значения
function t(n, f){ try { var r = f(); p(n, 'no throw', String(r)); } catch(e){ p(n, e.name) } }
t('ix sym', ()=>"".indexOf(Symbol("1")));
t('ix Object(sym)', ()=>"".indexOf(Object(Symbol("1"))));
t('ix prim->sym', ()=>"".indexOf({[Symbol.toPrimitive](){return Symbol("1")}}));
t('ix valueOf sym', ()=>"".indexOf({valueOf(){return Symbol("1")}, toString:null}));
t('ix toStr sym', ()=>"".indexOf({toString(){return Symbol("1")}}));
t('pos prim not callable', ()=>"a".indexOf("a", {[Symbol.toPrimitive]: 1}));
t('pos prim obj', ()=>"a".indexOf("a", {[Symbol.toPrimitive]: {}}));
t('ts false', ()=>String.prototype.toString.call(false));
t('ts sym', ()=>String.prototype.toString.call(Symbol('d')));
t('ts obj', ()=>String.prototype.toString.call({toString(){return 's'}}));
t('vo 1', ()=>String.prototype.valueOf.call(1));
t('vo undefined', ()=>String.prototype.valueOf.call());
t('lc undefined', ()=>String.prototype.localeCompare.call(undefined, ''));
t('rep sym this', ()=>String.prototype.replace.call(Symbol(), 'a', 'b'));
t('repall sym this', ()=>String.prototype.replaceAll.call(Symbol(), 'a', 'b'));
t('repall sym val', ()=>'a'.replaceAll('a', Symbol()));
t('repall sym search', ()=>'a'.replaceAll(Symbol(), 'b'));
t('iter nonobj', ()=>String.prototype[Symbol.iterator].call(undefined));
p(String.prototype[Symbol.iterator].name, String.prototype.valueOf.name, String.prototype.toLocaleLowerCase.name);
p('abc'.includes('a', 1), 'The'.includes('The', true), 'abc'.startsWith('a', -1), 'abc'.startsWith('b', 1));
try { p('a'.split({toString(){ throw new RangeError('x') }}, 0)); } catch (e) { p(e.name, e.message) }
