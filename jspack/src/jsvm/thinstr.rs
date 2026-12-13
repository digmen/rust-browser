// Тонкая строка `Str`: указатель 8 Б, счётчик ссылок и длина лежат в самой аллокации
// (по мотивам Boa JsString (MIT), core/string; здесь своя упрощённая раскладка: [счётчик usize][длина usize][байты UTF-8]).
// Нужна, чтобы значение V занимало 16 Б: Rc<str> — «жирный» указатель на 16 Б, а Str — на 8.
// Размер аллокации тот же, что у Rc<str> (16 Б заголовка + текст), но V с ней на 8 Б меньше.
use std::alloc::{Layout, alloc, dealloc, handle_alloc_error, realloc};
use std::cell::Cell;
use std::ptr::NonNull;

#[repr(C)]
struct Hdr { rc: Cell<usize>, len: usize }
const H: usize = std::mem::size_of::<Hdr>();

pub(super) struct Str(NonNull<Hdr>);

#[inline(always)]
fn layout(len: usize) -> Layout { unsafe { Layout::from_size_align_unchecked(H + len, 8) } }

impl Str {
    // новая строка из двух кусков (один из них часто пустой)
    pub(super) fn concat(a: &str, b: &str) -> Str {
        let len = a.len() + b.len();
        unsafe {
            let p = alloc(layout(len));
            if p.is_null() { handle_alloc_error(layout(len)); }
            let h = p as *mut Hdr;
            h.write(Hdr { rc: Cell::new(1), len });
            let d = p.add(H);
            std::ptr::copy_nonoverlapping(a.as_ptr(), d, a.len());
            std::ptr::copy_nonoverlapping(b.as_ptr(), d.add(a.len()), b.len());
            Str(NonNull::new_unchecked(h))
        }
    }
    #[inline] pub(super) fn new(s: &str) -> Str { Str::concat(s, "") }
    #[inline] pub(super) fn as_str(&self) -> &str {
        unsafe {
            let h = self.0.as_ptr();
            std::str::from_utf8_unchecked(std::slice::from_raw_parts((h as *const u8).add(H), (*h).len))
        }
    }
    #[inline] pub(super) fn ptr_eq(a: &Str, b: &Str) -> bool { a.0 == b.0 }
    #[inline] pub(super) fn strong_count(&self) -> usize { unsafe { (*self.0.as_ptr()).rc.get() } }
    // дописать текст в конец на месте (realloc у mimalloc чаще всего продлевает блок, не копируя); счётчик обязан быть 1
    pub(super) fn grow(self, add: &str) -> Str {
        if self.strong_count() != 1 { return Str::concat(&self, add); }
        unsafe {
            let h = self.0.as_ptr();
            let len = (*h).len;
            let newlen = len + add.len();
            std::mem::forget(self);
            let nb = realloc(h as *mut u8, layout(len), layout(newlen).size());
            if nb.is_null() { handle_alloc_error(layout(newlen)); }
            let nh = nb as *mut Hdr;
            (*nh).len = newlen;
            std::ptr::copy_nonoverlapping(add.as_ptr(), nb.add(H + len), add.len());
            Str(NonNull::new_unchecked(nh))
        }
    }
}
impl Clone for Str {
    #[inline] fn clone(&self) -> Str { unsafe { let r = &(*self.0.as_ptr()).rc; r.set(r.get() + 1); } Str(self.0) }
}
impl Drop for Str {
    #[inline] fn drop(&mut self) {
        unsafe {
            let h = self.0.as_ptr();
            let n = (*h).rc.get() - 1;
            if n == 0 { dealloc(h as *mut u8, layout((*h).len)); } else { (*h).rc.set(n); }
        }
    }
}
impl std::ops::Deref for Str { type Target = str; #[inline] fn deref(&self) -> &str { self.as_str() } }
impl AsRef<str> for Str { #[inline] fn as_ref(&self) -> &str { self.as_str() } }
impl std::borrow::Borrow<str> for Str { #[inline] fn borrow(&self) -> &str { self.as_str() } }
impl PartialEq for Str { #[inline] fn eq(&self, o: &Str) -> bool { self.0 == o.0 || self.as_str() == o.as_str() } }
impl Eq for Str {}
impl PartialOrd for Str { fn partial_cmp(&self, o: &Str) -> Option<std::cmp::Ordering> { Some(self.as_str().cmp(o.as_str())) } }
impl Ord for Str { fn cmp(&self, o: &Str) -> std::cmp::Ordering { self.as_str().cmp(o.as_str()) } }
impl std::hash::Hash for Str { #[inline] fn hash<S: std::hash::Hasher>(&self, h: &mut S) { self.as_str().hash(h) } }
impl std::fmt::Display for Str { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { std::fmt::Display::fmt(self.as_str(), f) } }
impl std::fmt::Debug for Str { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { std::fmt::Debug::fmt(self.as_str(), f) } }
impl Default for Str { fn default() -> Str { Str::new("") } }
impl From<&str> for Str { #[inline] fn from(s: &str) -> Str { Str::new(s) } }
impl From<&String> for Str { #[inline] fn from(s: &String) -> Str { Str::new(s) } }
impl From<String> for Str { #[inline] fn from(s: String) -> Str { Str::new(&s) } }
impl From<Box<str>> for Str { #[inline] fn from(s: Box<str>) -> Str { Str::new(&s) } }
impl From<std::rc::Rc<str>> for Str { #[inline] fn from(s: std::rc::Rc<str>) -> Str { Str::new(&s) } }
impl From<std::borrow::Cow<'_, str>> for Str { #[inline] fn from(s: std::borrow::Cow<'_, str>) -> Str { Str::new(&s) } }
