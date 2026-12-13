//! Поле адресной строки: текст, курсор и выделение. Ничего не знает про окно и рисование,
//! поэтому проверяется обычными тестами.

#[derive(Default)]
pub struct AddressBar {
    /// поле в фокусе: клавиши идут ему, а не странице
    pub focused: bool,
    text: Vec<char>,
    /// место курсора: номер знака, перед которым он стоит (0..=длина)
    cursor: usize,
    /// второй конец выделения; равен курсору, когда выделения нет
    anchor: usize,
    /// на сколько css-пикселей текст сдвинут влево, чтобы курсор был виден в длинном адресе
    pub scroll_x: f32,
}

impl AddressBar {
    pub fn new() -> AddressBar {
        AddressBar::default()
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Начать правку: в поле текущий адрес, всё выделено (как Cmd+L).
    pub fn start_edit(&mut self, current: &str) {
        self.text = current.chars().collect();
        self.focused = true;
        self.anchor = 0;
        self.cursor = self.text.len();
        self.scroll_x = 0.0;
    }

    /// Поставить курсор в место `at` (щелчок мышью по уже открытому полю).
    pub fn place(&mut self, at: usize) {
        self.cursor = at.min(self.text.len());
        self.anchor = self.cursor;
    }

    /// Закончить правку без перехода: введённое отбрасывается.
    pub fn blur(&mut self) {
        self.focused = false;
        self.scroll_x = 0.0;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }

    /// Выделенный участок (начало, конец) в знаках, если он есть.
    pub fn selection(&self) -> Option<(usize, usize)> {
        (self.anchor != self.cursor).then(|| (self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.text[a..b].iter().collect())
    }

    /// Удаляет выделенное, возвращает `true`, если оно было.
    fn delete_selection(&mut self) -> bool {
        match self.selection() {
            Some((a, b)) => {
                self.text.drain(a..b);
                self.cursor = a;
                self.anchor = a;
                true
            }
            None => false,
        }
    }

    /// Вставка на место курсора (выделенное заменяется). Управляющие знаки (переводы строк) отбрасываются.
    pub fn insert(&mut self, s: &str) {
        self.delete_selection();
        for c in s.chars().filter(|c| !c.is_control()) {
            self.text.insert(self.cursor, c);
            self.cursor += 1;
        }
        self.anchor = self.cursor;
    }

    pub fn backspace(&mut self) {
        if !self.delete_selection() && self.cursor > 0 {
            self.cursor -= 1;
            self.text.remove(self.cursor);
            self.anchor = self.cursor;
        }
    }

    pub fn delete(&mut self) {
        if !self.delete_selection() && self.cursor < self.text.len() {
            self.text.remove(self.cursor);
            self.anchor = self.cursor;
        }
    }

    /// Сдвигает курсор в `to`; без Shift выделение пропадает.
    fn move_to(&mut self, to: usize, extend: bool) {
        self.cursor = to.min(self.text.len());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn left(&mut self, extend: bool) {
        // стрелка при выделении без Shift: курсор уходит к левому краю выделения
        match self.selection() {
            Some((a, _)) if !extend => self.move_to(a, false),
            _ => self.move_to(self.cursor.saturating_sub(1), extend),
        }
    }

    pub fn right(&mut self, extend: bool) {
        match self.selection() {
            Some((_, b)) if !extend => self.move_to(b, false),
            _ => self.move_to(self.cursor + 1, extend),
        }
    }

    pub fn home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn end(&mut self, extend: bool) {
        self.move_to(self.text.len(), extend);
    }

    /// Знак, перед которым оказывается курсор при щелчке на расстоянии `x` от начала текста.
    /// `width` — ширина строки в тех же единицах.
    pub fn index_at(&self, x: f32, width: impl Fn(&str) -> f32) -> usize {
        let mut prefix = String::new();
        let mut prev = 0.0f32;
        for (i, c) in self.text.iter().enumerate() {
            prefix.push(*c);
            let next = width(&prefix);
            if x < (prev + next) / 2.0 {
                return i;
            }
            prev = next;
        }
        self.text.len()
    }

    /// Подбирает сдвиг текста так, чтобы курсор остался в видимой части поля шириной `inner_w`.
    /// `caret_x` — положение курсора от начала текста, `text_w` — ширина всего текста.
    pub fn fit(&mut self, caret_x: f32, text_w: f32, inner_w: f32) {
        self.scroll_x = fit_scroll(self.scroll_x, caret_x, text_w, inner_w);
    }
}

/// Новый сдвиг текста: курсор виден, справа от текста нет лишней пустоты.
pub fn fit_scroll(scroll: f32, caret_x: f32, text_w: f32, inner_w: f32) -> f32 {
    let mut s = scroll;
    if caret_x - s > inner_w {
        s = caret_x - inner_w;
    }
    if caret_x - s < 0.0 {
        s = caret_x;
    }
    if text_w - s < inner_w {
        s = text_w - inner_w;
    }
    s.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(s: &str) -> AddressBar {
        let mut b = AddressBar::new();
        b.start_edit(s);
        b
    }

    #[test]
    fn start_selects_all_and_typing_replaces() {
        let mut b = bar("https://a.b/");
        assert!(b.focused);
        assert_eq!(b.selected_text().as_deref(), Some("https://a.b/"));
        b.insert("rust");
        assert_eq!(b.text(), "rust");
        assert_eq!(b.cursor(), 4);
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn insert_in_middle_and_drop_control_chars() {
        let mut b = bar("ac");
        b.place(1);
        b.insert("b\n\t");
        assert_eq!(b.text(), "abc");
        assert_eq!(b.cursor(), 2);
    }

    #[test]
    fn backspace_and_delete() {
        let mut b = bar("abc");
        b.place(2);
        b.backspace();
        assert_eq!(b.text(), "ac");
        b.delete();
        assert_eq!(b.text(), "a");
        b.delete();
        assert_eq!(b.text(), "a");
        b.home(false);
        b.backspace();
        assert_eq!(b.text(), "a");
        b.select_all();
        b.backspace();
        assert_eq!(b.text(), "");
        assert_eq!(b.cursor(), 0);
    }

    #[test]
    fn arrows_home_end_and_shift_selection() {
        let mut b = bar("abcd");
        b.end(false);
        assert_eq!((b.cursor(), b.selection()), (4, None));
        b.left(false);
        b.left(true);
        assert_eq!(b.selected_text().as_deref(), Some("c"));
        // стрелка без Shift убирает выделение и уходит к его краю
        b.left(false);
        assert_eq!((b.cursor(), b.selection()), (2, None));
        b.right(false);
        b.right(false);
        b.right(false);
        assert_eq!(b.cursor(), 4);
        b.home(true);
        assert_eq!(b.selected_text().as_deref(), Some("abcd"));
        b.right(false);
        assert_eq!((b.cursor(), b.selection()), (4, None));
    }

    #[test]
    fn selection_deleted_by_delete_key_too() {
        let mut b = bar("abcd");
        b.place(1);
        b.right(true);
        b.right(true);
        b.delete();
        assert_eq!(b.text(), "ad");
        assert_eq!(b.cursor(), 1);
    }

    #[test]
    fn cyrillic_text_edits_by_chars() {
        let mut b = bar("пример");
        b.end(false);
        b.backspace();
        assert_eq!(b.text(), "приме");
    }

    #[test]
    fn click_position_by_width() {
        let b = bar("abcd");
        // каждая буква шириной 10
        let w = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(b.index_at(-5.0, w), 0);
        assert_eq!(b.index_at(4.0, w), 0);
        assert_eq!(b.index_at(6.0, w), 1);
        assert_eq!(b.index_at(24.0, w), 2);
        assert_eq!(b.index_at(500.0, w), 4);
    }

    #[test]
    fn scroll_keeps_caret_visible() {
        // короткий текст не сдвигается
        assert_eq!(fit_scroll(0.0, 30.0, 30.0, 100.0), 0.0);
        // курсор за правым краем: текст уезжает влево
        assert_eq!(fit_scroll(0.0, 150.0, 150.0, 100.0), 50.0);
        // курсор вернулся в начало
        assert_eq!(fit_scroll(50.0, 0.0, 150.0, 100.0), 0.0);
        // справа от конца текста пустоты нет
        assert_eq!(fit_scroll(80.0, 150.0, 150.0, 100.0), 50.0);
    }
}
