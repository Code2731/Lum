use std::ops::Range;

#[derive(Default)]
pub struct Composition {
    text: String,
    selection: Range<usize>,
    marked: bool,
}

impl Composition {
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn len(&self) -> usize {
        self.text.encode_utf16().count()
    }
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.then(|| 0..self.len())
    }
    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    pub fn substring(&self, range: Range<usize>) -> Option<String> {
        let range = bytes(&self.text, range)?;
        Some(self.text[range].to_owned())
    }

    pub fn select(&mut self, range: Range<usize>) -> bool {
        if bytes(&self.text, range.clone()).is_none() {
            return false;
        }
        self.selection = range;
        true
    }

    fn replace(&self, range: Option<Range<usize>>, text: &str) -> anyhow::Result<String> {
        anyhow::ensure!(
            !text.chars().any(char::is_control),
            "IME 텍스트에 제어문자가 있습니다"
        );
        let range = range.unwrap_or_else(|| self.marked().unwrap_or_else(|| self.selection()));
        let range = bytes(&self.text, range)
            .ok_or_else(|| anyhow::anyhow!("IME UTF-16 범위가 유효하지 않습니다"))?;
        let result = format!(
            "{}{}{}",
            &self.text[..range.start],
            text,
            &self.text[range.end..]
        );
        anyhow::ensure!(
            result.encode_utf16().count() <= 256,
            "IME 조합 길이는 256 UTF-16 단위 이하여야 합니다"
        );
        Ok(result)
    }

    pub fn mark(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
    ) -> anyhow::Result<()> {
        let replaced = self.replace(range.clone(), text)?;
        let start = range
            .unwrap_or_else(|| self.marked().unwrap_or_else(|| self.selection()))
            .start;
        let selected =
            selection.unwrap_or_else(|| text.encode_utf16().count()..text.encode_utf16().count());
        anyhow::ensure!(
            bytes(text, selected.clone()).is_some(),
            "IME 선택 범위가 유효하지 않습니다"
        );
        self.text = replaced;
        self.selection = start + selected.start..start + selected.end;
        self.marked = !self.text.is_empty();
        Ok(())
    }

    pub fn commit(&mut self, range: Option<Range<usize>>, text: &str) -> anyhow::Result<String> {
        let committed = self.replace(range, text)?;
        self.cancel();
        Ok(committed)
    }

    pub fn unmark(&mut self) -> String {
        let text = std::mem::take(&mut self.text);
        self.cancel();
        text
    }
}

fn bytes(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    if range.start > range.end {
        return None;
    }
    let offset = |target| {
        let mut utf16 = 0;
        for (index, ch) in text.char_indices() {
            if utf16 == target {
                return Some(index);
            }
            utf16 += ch.len_utf16();
        }
        (utf16 == target).then_some(text.len())
    };
    Some(offset(range.start)?..offset(range.end)?)
}

pub fn columns(text: &str) -> u16 {
    let mut parser = vt100::Parser::new(1, 4096, 0);
    parser.process(text.as_bytes());
    parser.screen().cursor_position().1
}

pub fn native_text_key(key: &gpui_kit::Keystroke, prefer_character: bool) -> bool {
    if prefer_character {
        return true;
    }
    if key.modifiers.control
        || key.modifiers.alt
        || key.modifiers.platform
        || key.modifiers.function
    {
        return false;
    }
    key.key == "space"
        || key.key.chars().count() == 1
        || key
            .key_char
            .as_ref()
            .is_some_and(|text| text.chars().any(|ch| !ch.is_control()))
}

#[cfg(test)]
mod tests {
    use super::{Composition, columns, native_text_key};
    use gpui_kit::Keystroke;

    #[test]
    fn korean_updates_remain_local_until_one_commit() {
        let mut composition = Composition::default();
        for text in ["ㅎ", "하", "한"] {
            composition.mark(None, text, None).unwrap();
        }
        assert_eq!(composition.text(), "한");
        assert_eq!(composition.commit(None, "한").unwrap(), "한");
        assert!(composition.marked().is_none());
        assert_eq!(composition.unmark(), "");
    }

    #[test]
    fn cancellation_does_not_commit_preedit() {
        let mut composition = Composition::default();
        composition.mark(None, "한", None).unwrap();
        assert_eq!(composition.commit(None, "").unwrap(), "");
        assert_eq!(composition.text(), "");
    }

    #[test]
    fn utf16_surrogates_and_combining_marks_are_not_split() {
        let mut composition = Composition::default();
        composition.mark(None, "한😀e\u{301}", Some(3..3)).unwrap();
        assert_eq!(composition.len(), 5);
        assert_eq!(composition.substring(1..3).unwrap(), "😀");
        assert!(composition.substring(1..2).is_none());
        assert!(!composition.select(2..2));
        assert_eq!(composition.substring(3..5).unwrap(), "e\u{301}");
        assert_eq!(columns("한e\u{301}"), 3);
    }

    #[test]
    fn ranged_edits_preserve_other_preedit_text() {
        let mut composition = Composition::default();
        composition.mark(None, "한글", None).unwrap();
        composition.mark(Some(1..2), "국", Some(1..1)).unwrap();
        assert_eq!(composition.text(), "한국");
        assert_eq!(composition.selection(), 2..2);
        assert_eq!(composition.commit(Some(1..2), "국어").unwrap(), "한국어");
    }

    #[test]
    fn invalid_updates_do_not_destroy_composition() {
        let mut composition = Composition::default();
        composition.mark(None, "한", None).unwrap();
        assert!(composition.mark(Some(99..99), "x", None).is_err());
        assert!(composition.mark(None, "x", Some(3..3)).is_err());
        assert!(composition.commit(None, "\x1b").is_err());
        assert!(composition.mark(None, &"x".repeat(257), None).is_err());
        assert_eq!(composition.text(), "한");
    }

    #[test]
    fn unmark_commits_once_and_reset_cancels() {
        let mut composition = Composition::default();
        composition.mark(None, "한", None).unwrap();
        assert_eq!(composition.unmark(), "한");
        assert_eq!(composition.unmark(), "");
        composition.mark(None, "글", None).unwrap();
        composition.cancel();
        assert_eq!(composition.unmark(), "");
    }

    #[test]
    fn printable_keys_use_native_path_but_control_keys_keep_encoder() {
        let key = |text| Keystroke::parse(text).unwrap();
        for text in ["a", "shift-a", "space"] {
            assert!(native_text_key(&key(text), false));
        }
        for text in ["enter", "escape", "ctrl-c", "up", "f1", "alt-x"] {
            assert!(!native_text_key(&key(text), false));
        }
        assert!(native_text_key(&key("ctrl-alt-a"), true));
    }
}
