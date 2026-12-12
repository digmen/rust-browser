// Сборка замкнутых пар «функция ↔ её prototype»: Rc циклы не видит, а `function C(){}` с обращением к C.prototype
// образует цикл C → объект функции → prototype → constructor → C. Такие пары запоминаются и периодически проверяются:
// если на функцию и её prototype больше никто не ссылается, цикл разрывается.
use super::*;

impl VM {
    // запомнить функцию, у которой появился prototype с обратной ссылкой constructor
    pub(super) fn note_ctor(&mut self, c: &Rc<Clo>) {
        if self.ctors.len() >= self.ctors_gc { self.collect_ctors(); }
        self.ctors.push(c.clone());
    }
    #[cold]
    fn collect_ctors(&mut self) {
        let list = std::mem::take(&mut self.ctors);
        let mut keep = Vec::with_capacity(list.len() / 2);
        for c in list {
            if self.ctor_dead(&c) { continue; }
            if Rc::strong_count(&c) > 1 { keep.push(c); }
        }
        self.ctors_gc = keep.len() * 2 + 4096;
        self.ctors = keep;
    }
    // ссылки на c: список запоминаний (1), prototype.constructor (1), ячейка кадра, где функция объявлена (если кадр больше никому не нужен)
    fn ctor_dead(&self, c: &Rc<Clo>) -> bool {
        let (kp, kc) = (self.kk.prototype, self.kk.constructor);
        let Some(fo) = c.obj.get() else { return false };
        if Rc::strong_count(fo) != 1 { return false; }
        let p = {
            let fb = fo.borrow();
            let Some((_, V::O(p))) = fb.props.at(kp) else { return false };
            p.clone()
        };
        // p: одна ссылка у объекта функции и наша
        if Rc::strong_count(&p) != 2 { return false; }
        {
            let pb = p.borrow();
            match pb.props.at(kc) { Some((_, V::C(x))) if Rc::ptr_eq(x, c) => {}, _ => return false }
        }
        // ячейки кадра, в котором функция создана: считаем ссылки на кадр и на функцию
        let env = &c.env;
        let slots = unsafe { &mut *env.s.get() };
        let (mut ns, mut selfref) = (0usize, 0usize);
        for v in slots.iter() {
            if let V::C(x) = v {
                if Rc::ptr_eq(&x.env, env) {
                    ns += 1;
                    if Rc::ptr_eq(x, c) { selfref += 1; } else if Rc::strong_count(x) != 1 { return false; }
                }
            }
        }
        // методы на prototype и свойства самой функции: замыкания того же кадра, на которые больше никто не ссылается
        let mut extra = 0usize;
        for (o, skip) in [(&p, kc), (fo, kp)] {
            for (k, v) in o.borrow().props.iter() {
                if *k == skip { continue; }
                if let V::C(x) = v { if Rc::ptr_eq(&x.env, env) { if Rc::strong_count(x) == 1 { extra += 1; } else { return false; } } }
            }
        }
        // c: список запоминаний (1) + constructor (1) + ячейки кадра
        let c_expected = 2 + selfref;
        if Rc::strong_count(c) != c_expected { return false; }
        // кадр: только замыкания из его же ячеек (и c, если она не из ячейки, держит кадр через env, учтено в ns только при нахождении в ячейке)
        let env_expected = extra + if selfref > 0 { ns } else { ns + 1 };
        if Rc::strong_count(env) != env_expected { return false; }
        // всё, что ссылается на c, лежит в этом самом замкнутом куске: разрываем
        if let Some((_, v)) = p.borrow_mut().props.at_mut(kc) { *v = V::U; }
        let old = std::mem::take(slots);
        drop(old);
        true
    }
}
