// Выполнение верхнего уровня скрипта.
use super::*;

// выполнить верхний уровень скрипта: его var и function становятся свойствами window, видимыми другим скриптам
pub(super) fn exec_script(vm: &mut VM, pfid: u32, top: &[(String, u32)]) -> Option<String> {
    let nslots = vm.fns[pfid as usize].nslots as usize;
    let sid = vm.scripts.len() as u32;
    let frame = Rc::new(Frame { s: UnsafeCell::new(vec![V::U; nslots]), up: None, this: vm.global.clone() });
    vm.scripts.push(frame.clone());
    let g = vm.global.clone();
    for (name, slot) in top {
        if name.starts_with(' ') { continue; }
        let k = vm.ks(name);
        let old = if let V::O(o) = &g { o.borrow().props.at(k).map(|(_, v)| v.clone()) } else { None };
        let cur = match old { Some(V::Acc(a)) => match a.0 { V::Nat(Nat::GSlot(s2, i2)) => vm.slot_get(s2, i2), _ => V::U }, Some(v) => v, None => V::U };
        unsafe { (&mut *frame.s.get())[*slot as usize] = cur; }
        let acc = V::Acc(Rc::new((V::Nat(Nat::GSlot(sid, *slot)), V::Nat(Nat::GSlotSet(sid, *slot)))));
        if let V::O(o) = &g { let mut ob = o.borrow_mut(); match ob.props.at_mut(k) { Some(e) => e.1 = acc, None => ob.props.push((k, acc)) } }
    }
    let sl = unsafe { (*frame.s.get()).as_mut_ptr() };
    vm.run(pfid, sl, None, &g, Some(&frame));
    vm.exc.take().map(|e| { let m = vm.to_str(&e); vm.last_exc = Some(e); m.to_string() })
}
