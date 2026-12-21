//! Pure-Rust text editing state for `<input>` and `<textarea>` DOM nodes.
//!
//! Positions are stored as Unicode scalar-value (char) offsets, matching the
//! offsets used by the retained DOM string helpers and avoiding UTF-8 boundary
//! panics when editing multi-byte text.

/// Per-node editing state retained by [`crate::render::RootView`].
#[derive(Debug, Clone, PartialEq)]
pub struct TextInputState {
    /// Caret offset in chars (`0..=value.chars().count()`).
    pub cursor: usize,
    /// Fixed side of an active selection, if any. The selection range is the
    /// normalized interval between `selection_anchor` and `cursor`.
    pub selection_anchor: Option<usize>,
    /// Horizontal scroll offset in logical pixels (used by single-line inputs).
    pub scroll_x: f32,
}

impl Default for TextInputState {
    fn default() -> Self {
        Self {
            cursor: 0,
            selection_anchor: None,
            scroll_x: 0.0,
        }
    }
}

impl TextInputState {
    pub fn new(cursor: usize) -> Self {
        Self {
            cursor,
            selection_anchor: None,
            scroll_x: 0.0,
        }
    }

    /// Creates state with the caret at the end of `value`.
    pub fn at_end(value: &str) -> Self {
        Self::new(value.chars().count())
    }

    pub fn char_len(value: &str) -> usize {
        value.chars().count()
    }

    /// Normalized selection range `(start, end)` in chars when non-empty.
    pub fn selection_range(&self, value: &str) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        let len = Self::char_len(value);
        let a = anchor.min(len);
        let c = self.cursor.min(len);
        if a == c {
            None
        } else {
            Some((a.min(c), a.max(c)))
        }
    }

    pub fn has_selection(&self, value: &str) -> bool {
        self.selection_range(value).is_some()
    }

    pub fn selected_text(&self, value: &str) -> Option<String> {
        let (start, end) = self.selection_range(value)?;
        Some(value.chars().skip(start).take(end - start).collect())
    }

    pub fn clear_selection(&mut self) {
        self.selection_anchor = None;
    }

    pub fn select_all(&mut self, value: &str) {
        let len = Self::char_len(value);
        self.cursor = len;
        self.selection_anchor = if len == 0 { None } else { Some(0) };
    }

    /// Removes the active selection (if any), moving the caret to its start.
    fn delete_selection(&mut self, value: &mut String) -> bool {
        let Some((start, end)) = self.selection_range(value) else {
            self.selection_anchor = None;
            return false;
        };
        let byte_start = char_to_byte(value, start);
        let byte_end = char_to_byte(value, end);
        value.replace_range(byte_start..byte_end, "");
        self.cursor = start;
        self.selection_anchor = None;
        self.scroll_x = 0.0;
        true
    }

    /// Inserts `text` at the caret, replacing any active selection.
    pub fn insert(&mut self, value: &mut String, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let had_selection = self.has_selection(value);
        if had_selection {
            self.delete_selection(value);
        }
        let pos = self.cursor.min(Self::char_len(value));
        let byte = char_to_byte(value, pos);
        value.insert_str(byte, text);
        self.cursor = pos + text.chars().count();
        self.selection_anchor = None;
        self.scroll_x = 0.0;
        true
    }

    /// Deletes the selection, or the character before the caret.
    pub fn backspace(&mut self, value: &mut String) -> bool {
        if self.delete_selection(value) {
            return true;
        }
        let len = Self::char_len(value);
        let pos = self.cursor.min(len);
        if pos == 0 {
            return false;
        }
        let start = char_to_byte(value, pos - 1);
        let end = char_to_byte(value, pos);
        value.replace_range(start..end, "");
        self.cursor = pos - 1;
        self.selection_anchor = None;
        self.scroll_x = 0.0;
        true
    }

    /// Deletes the selection, or the character after the caret.
    pub fn delete(&mut self, value: &mut String) -> bool {
        if self.delete_selection(value) {
            return true;
        }
        let len = Self::char_len(value);
        let pos = self.cursor.min(len);
        if pos >= len {
            return false;
        }
        let start = char_to_byte(value, pos);
        let end = char_to_byte(value, pos + 1);
        value.replace_range(start..end, "");
        self.cursor = pos;
        self.selection_anchor = None;
        self.scroll_x = 0.0;
        true
    }

    /// Copies the selected text without modifying the value.
    pub fn copy_selection(&self, value: &str) -> Option<String> {
        self.selected_text(value)
    }

    /// Cuts the selected text, returning it for the clipboard.
    pub fn cut_selection(&mut self, value: &mut String) -> Option<String> {
        let text = self.selected_text(value)?;
        self.delete_selection(value);
        Some(text)
    }

    fn apply_cursor_move(&mut self, old_cursor: usize, target: usize, extend: bool) {
        if extend {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(old_cursor);
            }
            self.cursor = target;
            if self.selection_anchor == Some(target) {
                self.selection_anchor = None;
            }
        } else {
            self.selection_anchor = None;
            self.cursor = target;
        }
    }

    pub fn move_left(&mut self, value: &str, extend: bool, word: bool) {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        if !extend {
            if let Some((start, _)) = self.selection_range(value) {
                self.apply_cursor_move(old, start, false);
                return;
            }
        }
        let target = if word {
            prev_word_boundary(&chars, old)
        } else {
            old.saturating_sub(1)
        };
        self.apply_cursor_move(old, target, extend);
    }

    pub fn move_right(&mut self, value: &str, extend: bool, word: bool) {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        if !extend {
            if let Some((_, end)) = self.selection_range(value) {
                self.apply_cursor_move(old, end, false);
                return;
            }
        }
        let target = if word {
            next_word_boundary(&chars, old)
        } else {
            (old + 1).min(chars.len())
        };
        self.apply_cursor_move(old, target, extend);
    }

    pub fn move_home(&mut self, value: &str, extend: bool) {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        let target = line_bounds(&chars, old).0;
        self.apply_cursor_move(old, target, extend);
    }

    pub fn move_end(&mut self, value: &str, extend: bool) {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        let target = line_bounds(&chars, old).1;
        self.apply_cursor_move(old, target, extend);
    }

    /// Moves up one line, preserving the column where possible. Returns `true`
    /// if the caret moved.
    pub fn move_up(&mut self, value: &str, extend: bool) -> bool {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        let (line_start, _line_end) = line_bounds(&chars, old);
        if line_start == 0 {
            return false;
        }
        let col = old - line_start;
        let prev_line_end = line_start - 1; // index of '\n'
        let prev_line_start = chars[..prev_line_end]
            .iter()
            .rposition(|&c| c == '\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let prev_len = prev_line_end - prev_line_start;
        let target = prev_line_start + col.min(prev_len);
        if target == old && self.selection_anchor.is_none() {
            return false;
        }
        self.apply_cursor_move(old, target, extend);
        true
    }

    /// Moves down one line, preserving the column where possible. Returns `true`
    /// if the caret moved.
    pub fn move_down(&mut self, value: &str, extend: bool) -> bool {
        let chars: Vec<char> = value.chars().collect();
        let old = self.cursor.min(chars.len());
        let (line_start, line_end) = line_bounds(&chars, old);
        if line_end >= chars.len() {
            return false;
        }
        let col = old - line_start;
        let next_line_start = line_end + 1;
        let next_line_end = chars[next_line_start..]
            .iter()
            .position(|&c| c == '\n')
            .map(|i| next_line_start + i)
            .unwrap_or(chars.len());
        let target = next_line_start + col.min(next_line_end - next_line_start);
        if target == old && self.selection_anchor.is_none() {
            return false;
        }
        self.apply_cursor_move(old, target, extend);
        true
    }

    /// Reconciles a controlled `SET_ATTR("value", ...)` command.
    ///
    /// When Java echoes back the exact value already held natively (e.g. after an
    /// `oninput` handler updates reactive state), the caret and selection are
    /// preserved. When Java deliberately sets a different value (e.g. resetting a
    /// draft to `""`), the caret is clamped into `0..=new_len` and selection cleared.
    pub fn apply_value_set(&mut self, previous: &str, next: &str) {
        if previous == next {
            let len = Self::char_len(next);
            if self.cursor > len {
                self.cursor = len;
            }
            if let Some(anchor) = self.selection_anchor {
                if anchor > len {
                    self.selection_anchor = Some(len);
                }
            }
        } else {
            self.on_external_value_changed(next);
        }
    }

    /// Handles an external value replacement (clamps cursor and clears selection).
    pub fn on_external_value_changed(&mut self, new_value: &str) {
        let len = Self::char_len(new_value);
        if self.cursor > len {
            self.cursor = len;
        }
        self.selection_anchor = None;
        self.scroll_x = 0.0;
    }
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte, _)| byte)
        .unwrap_or(s.len())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_boundary(chars: &[char], from: usize) -> usize {
    let mut i = from.min(chars.len());
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    if i == 0 {
        return 0;
    }
    let word = is_word_char(chars[i - 1]);
    while i > 0 {
        let prev = chars[i - 1];
        if prev.is_whitespace() || is_word_char(prev) != word {
            break;
        }
        i -= 1;
    }
    i
}

fn next_word_boundary(chars: &[char], from: usize) -> usize {
    let len = chars.len();
    let mut i = from.min(len);
    if i >= len {
        return len;
    }
    if chars[i].is_whitespace() {
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
    }
    if i >= len {
        return len;
    }
    let word = is_word_char(chars[i]);
    if word {
        while i < len && is_word_char(chars[i]) {
            i += 1;
        }
    } else if !chars[i].is_whitespace() {
        while i < len && !chars[i].is_whitespace() && !is_word_char(chars[i]) {
            i += 1;
        }
    }
    i
}

/// Returns `(line_start, line_end)` char offsets for the line containing `pos`.
fn line_bounds(chars: &[char], pos: usize) -> (usize, usize) {
    let pos = pos.min(chars.len());
    let start = chars[..pos]
        .iter()
        .rposition(|&c| c == '\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let end = chars[pos..]
        .iter()
        .position(|&c| c == '\n')
        .map(|i| pos + i)
        .unwrap_or(chars.len());
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_middle_backspace_and_delete() {
        let mut value = "hello".to_string();
        let mut st = TextInputState::new(2);
        assert!(st.insert(&mut value, "XY"));
        assert_eq!(value, "heXYllo");
        assert_eq!(st.cursor, 4);
        assert_eq!(st.selection_anchor, None);

        // Backspace removes char before caret (middle).
        assert!(st.backspace(&mut value));
        assert_eq!(value, "heXllo");
        assert_eq!(st.cursor, 3);

        // Delete removes char after caret.
        assert!(st.delete(&mut value));
        assert_eq!(value, "heXlo");
        assert_eq!(st.cursor, 3);

        // Delete at end is a no-op.
        st.cursor = value.chars().count();
        assert!(!st.delete(&mut value));
        assert!(!st.backspace(&mut "".into()));
    }

    #[test]
    fn unicode_editing_uses_char_offsets() {
        let mut value = "café".to_string();
        let mut st = TextInputState::new(3); // before é
        assert!(st.insert(&mut value, "!"));
        assert_eq!(value, "caf!é");
        assert_eq!(st.cursor, 4);
        assert!(st.backspace(&mut value));
        assert_eq!(value, "café");
        assert_eq!(st.cursor, 3);
    }

    #[test]
    fn shift_selection_copy_cut_paste_and_select_all() {
        let mut value = "hello world".to_string();
        let mut st = TextInputState::new(0);
        st.move_right(&value, false, false);
        st.move_right(&value, true, false);
        st.move_right(&value, true, false);
        assert_eq!(st.cursor, 3);
        assert_eq!(st.selection_anchor, Some(1));
        assert_eq!(st.selection_range(&value), Some((1, 3)));
        assert_eq!(st.copy_selection(&value).as_deref(), Some("el"));

        // Insert replaces selection.
        assert!(st.insert(&mut value, "X"));
        assert_eq!(value, "hXlo world");
        assert_eq!(st.cursor, 2);
        assert_eq!(st.selection_anchor, None);

        // Select all then cut.
        st.select_all(&value);
        assert_eq!(st.selection_range(&value), Some((0, value.chars().count())));
        assert_eq!(st.cut_selection(&mut value).as_deref(), Some("hXlo world"));
        assert_eq!(value, "");
        assert_eq!(st.cursor, 0);
        assert_eq!(st.selection_anchor, None);

        // Paste at cursor.
        assert!(st.insert(&mut value, "pasted"));
        assert_eq!(value, "pasted");
        assert_eq!(st.cursor, 6);
    }

    #[test]
    fn selection_shift_backward_and_collapse_without_shift() {
        let value = "abcdef";
        let mut st = TextInputState::new(4);
        st.move_left(&value, true, false);
        st.move_left(&value, true, false);
        assert_eq!(st.selection_range(&value), Some((2, 4)));
        assert_eq!(st.cursor, 2);
        // Non-shift right collapses selection to end without extending.
        st.move_right(&value, false, false);
        assert_eq!(st.selection_anchor, None);
        assert_eq!(st.cursor, 4);

        // Backspace with selection deletes selection only.
        let mut value = "abcdef".to_string();
        st.select_all(&value);
        assert!(st.backspace(&mut value));
        assert_eq!(value, "");
        assert_eq!(st.cursor, 0);
    }

    #[test]
    fn home_end_and_word_jumps() {
        let value = "foo bar_baz qux";
        let mut st = TextInputState::new(0);
        st.move_right(&value, false, true);
        assert_eq!(st.cursor, 3); // end of "foo"
        st.move_right(&value, false, true);
        assert_eq!(st.cursor, 11); // end of "bar_baz"
        st.move_left(&value, false, true);
        assert_eq!(st.cursor, 4); // start of "bar_baz"
        st.move_left(&value, false, true);
        assert_eq!(st.cursor, 0);

        st.cursor = 7;
        st.move_home(&value, false);
        assert_eq!(st.cursor, 0);
        st.move_end(&value, false);
        assert_eq!(st.cursor, value.chars().count());
        st.cursor = 0;
        st.move_end(&value, true);
        assert_eq!(st.selection_range(&value), Some((0, value.chars().count())));
    }

    #[test]
    fn textarea_newlines_and_vertical_movement() {
        let value = "abc\nde\nfghij";
        let mut st = TextInputState::new(0);
        st.move_down(&value, false);
        assert_eq!(st.cursor, 4); // start of line 2
        st.move_end(&value, false);
        assert_eq!(st.cursor, 6);
        st.move_down(&value, false);
        assert_eq!(st.cursor, 9); // line 3 col 2 (clamped/positioned)
        st.move_down(&value, false);
        assert_eq!(st.cursor, 9, "down at last line stays put");
        st.move_up(&value, false);
        assert_eq!(st.cursor, 6);
        st.move_up(&value, false);
        assert_eq!(st.cursor, 2); // line 1 col 2

        let mut text = "line1".to_string();
        let mut st2 = TextInputState::new(5);
        assert!(st2.insert(&mut text, "\nline2"));
        assert_eq!(text, "line1\nline2");
        assert_eq!(st2.cursor, 11);
    }

    #[test]
    fn controlled_value_echo_preserves_cursor_but_external_reset_clamps() {
        let mut value = "abcdef".to_string();
        let mut st = TextInputState::new(2);
        st.selection_anchor = Some(4);

        // Echo of same value preserves cursor and selection.
        st.apply_value_set(&value, &value.clone());
        assert_eq!(st.cursor, 2);
        assert_eq!(st.selection_anchor, Some(4));
        assert_eq!(st.selection_range(&value), Some((2, 4)));

        // External reset to a shorter value clamps cursor and clears selection.
        value = "x".to_string();
        st.apply_value_set("abcdef", &value);
        assert_eq!(st.cursor, 1);
        assert_eq!(st.selection_anchor, None);

        // External clear resets cursor to 0.
        value.clear();
        st.apply_value_set("x", &value);
        assert_eq!(st.cursor, 0);
        assert_eq!(st.selection_anchor, None);
    }
}
