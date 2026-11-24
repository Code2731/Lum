use gpui_kit::*;
use vt100::{Color, Screen};

pub const FONT_SIZE: f32 = 14.;
pub const ROW_HEIGHT: f32 = 18.;
pub const BACKGROUND: u32 = 0x0d1117;
pub const FOREGROUND: u32 = 0xc9d1d9;

#[derive(Clone, Copy)]
pub struct Selection {
    pub anchor: (u16, u16),
    pub end: (u16, u16),
    pub dragging: bool,
}

impl Selection {
    pub fn ranges(&self, screen: &Screen) -> Vec<(u16, u16, u16)> {
        let (rows, cols) = screen.size();
        let (start, end) = if self.anchor <= self.end {
            (self.anchor, self.end)
        } else {
            (self.end, self.anchor)
        };
        (start.0..=end.0.min(rows - 1))
            .map(|row| {
                let mut left = if row == start.0 {
                    start.1.min(cols - 1)
                } else {
                    0
                };
                let mut right = if row == end.0 {
                    end.1.min(cols - 1)
                } else {
                    cols - 1
                };
                if screen
                    .cell(row, left)
                    .is_some_and(|cell| cell.is_wide_continuation())
                {
                    left = left.saturating_sub(1);
                }
                if screen.cell(row, right).is_some_and(|cell| cell.is_wide()) {
                    right = (right + 1).min(cols - 1);
                }
                (row, left, right)
            })
            .collect()
    }

    pub fn text(&self, screen: &Screen) -> String {
        let ranges = self.ranges(screen);
        let mut result = String::new();
        for (index, &(row, left, right)) in ranges.iter().enumerate() {
            let mut line = String::new();
            for col in left..=right {
                if let Some(cell) = screen.cell(row, col) {
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let text = cell.contents();
                    line.push_str(if text.is_empty() { " " } else { &text });
                }
            }
            let wrapped = right == screen.size().1 - 1 && screen.row_wrapped(row);
            result.push_str(&line);
            if index + 1 < ranges.len() && !wrapped {
                result.push('\n');
            }
        }
        result
    }
}

pub fn scroll_history(parser: &mut vt100::Parser, lines: i32) {
    if parser.screen().alternate_screen() {
        return;
    }
    let offset = parser.screen().scrollback();
    let next = if lines >= 0 {
        offset.saturating_add(lines as usize)
    } else {
        offset.saturating_sub(lines.unsigned_abs() as usize)
    };
    parser.set_scrollback(next);
}

const PALETTE: [u32; 16] = [
    0x161b22, 0xf85149, 0x3fb950, 0xd29922, 0x58a6ff, 0xbc8cff, 0x39c5cf, 0xb1bac4, 0x6e7681,
    0xff7b72, 0x56d364, 0xe3b341, 0x79c0ff, 0xd2a8ff, 0x56d4dd, 0xf0f6fc,
];

pub fn color(value: Color, default: u32) -> u32 {
    match value {
        Color::Default => default,
        Color::Rgb(r, g, b) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        Color::Idx(index @ 0..=15) => PALETTE[index as usize],
        Color::Idx(index @ 16..=231) => {
            let index = index - 16;
            let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n as u32 };
            (level(index / 36) << 16) | (level((index / 6) % 6) << 8) | level(index % 6)
        }
        Color::Idx(index) => {
            let level = 8 + (index as u32 - 232) * 10;
            (level << 16) | (level << 8) | level
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Cell {
    pub row: u16,
    pub col: u16,
    pub width: u16,
    pub text: String,
    pub foreground: u32,
    pub background: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub cursor: bool,
}

pub fn cells(screen: &Screen) -> Vec<Cell> {
    let (rows, cols) = screen.size();
    let cursor = screen.cursor_position();
    let mut result = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let mut foreground = color(cell.fgcolor(), FOREGROUND);
            let mut background = color(cell.bgcolor(), BACKGROUND);
            if cell.inverse() {
                std::mem::swap(&mut foreground, &mut background);
            }
            let text = cell.contents();
            let width = if cell.is_wide() { 2 } else { 1 };
            let cursor = screen.scrollback() == 0
                && !screen.hide_cursor()
                && cursor.0 == row
                && cursor.1 >= col
                && cursor.1 < col + width;
            if text.is_empty() && background == BACKGROUND && !cursor {
                continue;
            }
            result.push(Cell {
                row,
                col,
                width,
                text,
                foreground,
                background,
                bold: cell.bold(),
                italic: cell.italic(),
                underline: cell.underline(),
                cursor,
            });
        }
    }
    result
}

pub fn render_cells(screen: &Screen, width: f32) -> Vec<AnyElement> {
    use gpui_kit::prelude::FluentBuilder;
    cells(screen)
        .into_iter()
        .map(|cell| {
            // 각 셀의 위치를 고정해 공백·전각 문자 때문에 열 위치가 바뀌지 않게 한다.
            div()
                .absolute()
                .left(px(cell.col as f32 * width))
                .top(px(cell.row as f32 * ROW_HEIGHT))
                .w(px(cell.width as f32 * width))
                .h(px(ROW_HEIGHT))
                .overflow_hidden()
                .bg(rgb(cell.background))
                .text_color(rgb(cell.foreground))
                .when(cell.bold, |element| element.font_weight(FontWeight::BOLD))
                .when(cell.italic, |element| element.italic())
                .when(cell.underline, |element| element.underline())
                .when(cell.cursor, |element| {
                    element.border_b_2().border_color(rgb(FOREGROUND))
                })
                .child(cell.text)
                .into_any_element()
        })
        .collect()
}

pub fn cell_width(cx: &App) -> f32 {
    let font = Font {
        family: "Cascadia Mono".into(),
        ..Default::default()
    };
    let id = cx.text_system().resolve_font(&font);
    cx.text_system()
        .advance(id, px(FONT_SIZE), 'M')
        .map(|size| f32::from(size.width))
        .unwrap_or(8.4)
        .max(1.)
}

pub fn encode_key(key: &Keystroke, application_cursor: bool) -> Option<Vec<u8>> {
    if key.modifiers.platform || key.modifiers.function {
        return None;
    }
    let modifier = 1
        + key.modifiers.shift as u8
        + 2 * key.modifiers.alt as u8
        + 4 * key.modifiers.control as u8;
    let direction = match key.key.as_str() {
        "up" => Some('A'),
        "down" => Some('B'),
        "right" => Some('C'),
        "left" => Some('D'),
        "home" => Some('H'),
        "end" => Some('F'),
        _ => None,
    };
    if let Some(direction) = direction {
        return Some(
            if modifier > 1 {
                format!("\x1b[1;{modifier}{direction}")
            } else if application_cursor {
                format!("\x1bO{direction}")
            } else {
                format!("\x1b[{direction}")
            }
            .into_bytes(),
        );
    }
    if let Some(final_byte) = match key.key.as_str() {
        "f1" => Some('P'),
        "f2" => Some('Q'),
        "f3" => Some('R'),
        "f4" => Some('S'),
        _ => None,
    } {
        return Some(
            if modifier > 1 {
                format!("\x1b[1;{modifier}{final_byte}")
            } else {
                format!("\x1bO{final_byte}")
            }
            .into_bytes(),
        );
    }
    if let Some(number) = match key.key.as_str() {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
        "f5" => Some(15),
        "f6" => Some(17),
        "f7" => Some(18),
        "f8" => Some(19),
        "f9" => Some(20),
        "f10" => Some(21),
        "f11" => Some(23),
        "f12" => Some(24),
        _ => None,
    } {
        return Some(
            if modifier > 1 {
                format!("\x1b[{number};{modifier}~")
            } else {
                format!("\x1b[{number}~")
            }
            .into_bytes(),
        );
    }
    let mut bytes = match key.key.as_str() {
        "enter" => vec![13],
        "escape" => vec![27],
        "backspace" => vec![127],
        "tab" if key.modifiers.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![9],
        "space" if key.modifiers.control => vec![0],
        "space" => vec![32],
        _ if key.modifiers.control => {
            let character = key.key.chars().next()?;
            if key.key.chars().count() != 1 {
                return None;
            }
            let character = character.to_ascii_uppercase();
            match character {
                '@'..='_' => vec![(character as u8) & 31],
                ' ' => vec![0],
                '?' => vec![127],
                _ => return None,
            }
        }
        _ => {
            let text = key.key_char.as_deref().or_else(|| {
                if key.key.chars().count() == 1 {
                    Some(key.key.as_str())
                } else {
                    None
                }
            })?;
            text.as_bytes().to_vec()
        }
    };
    if key.modifiers.alt {
        bytes.insert(0, 27);
    }
    Some(bytes)
}

pub struct Paste {
    pub bytes: Vec<u8>,
    pub multiline: bool,
}

pub fn prepare_paste(text: &str, bracketed: bool) -> anyhow::Result<Paste> {
    anyhow::ensure!(text.len() <= 16 * 1024, "붙여넣기는 16 KiB 이하여야 합니다");
    anyhow::ensure!(
        !text
            .chars()
            .any(|ch| (ch.is_control() && !matches!(ch, '\r' | '\n' | '\t'))
                || ('\u{80}'..='\u{9f}').contains(&ch)),
        "붙여넣기에 허용되지 않는 제어문자가 있습니다"
    );
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let multiline = normalized.contains('\n');
    let bytes = if bracketed {
        format!("\x1b[200~{normalized}\x1b[201~").into_bytes()
    } else {
        normalized.replace('\n', "\r").into_bytes()
    };
    Ok(Paste { bytes, multiline })
}

#[cfg(test)]
mod tests {
    use super::{BACKGROUND, FOREGROUND, PALETTE, cells, color, encode_key, prepare_paste};
    use gpui_kit::Keystroke;
    use vt100::Color;

    #[test]
    fn selection_preserves_explicit_trailing_and_blank_spaces() {
        let mut parser = vt100::Parser::new(2, 8, 0);
        parser.process(b"abc  ");
        let selection = super::Selection {
            anchor: (0, 0),
            end: (0, 4),
            dragging: false,
        };
        assert_eq!(selection.text(parser.screen()), "abc  ");
        let spaces = super::Selection {
            anchor: (0, 3),
            end: (0, 4),
            dragging: false,
        };
        assert_eq!(spaces.text(parser.screen()), "  ");
    }

    #[test]
    fn multiline_selection_preserves_spaces_and_line_breaks() {
        let mut parser = vt100::Parser::new(2, 6, 0);
        parser.process("한  \r\n끝 ".as_bytes());
        let selection = super::Selection {
            anchor: (1, 2),
            end: (0, 0),
            dragging: false,
        };
        assert_eq!(selection.text(parser.screen()), "한    \n끝 ");
    }

    #[test]
    fn selection_handles_reverse_wide_combining_and_blank_cells() {
        let mut parser = vt100::Parser::new(3, 12, 0);
        parser.process("한글 e\u{301}\r\nnext".as_bytes());
        let selection = super::Selection {
            anchor: (1, 3),
            end: (0, 1),
            dragging: false,
        };
        assert_eq!(selection.text(parser.screen()), "한글 e\u{301}      \nnext");
        assert_eq!(selection.ranges(parser.screen())[0].1, 0);
    }

    #[test]
    fn selection_joins_soft_wraps_without_extra_newlines() {
        let mut parser = vt100::Parser::new(3, 4, 0);
        parser.process(b"abcdef");
        let selection = super::Selection {
            anchor: (0, 0),
            end: (1, 1),
            dragging: false,
        };
        assert_eq!(selection.text(parser.screen()), "abcdef");
    }

    #[test]
    fn history_clamps_hides_cursor_and_returns_to_live_output() {
        let mut parser = vt100::Parser::new(2, 20, 4);
        parser.process(b"one\r\ntwo\r\nthree\r\nfour");
        let live = parser.screen().contents();
        super::scroll_history(&mut parser, 100);
        assert_eq!(parser.screen().scrollback(), 2);
        assert!(parser.screen().contents().starts_with("one"));
        assert!(!cells(parser.screen()).iter().any(|cell| cell.cursor));
        parser.process(b"\r\nfive");
        assert!(parser.screen().scrollback() > 0);
        super::scroll_history(&mut parser, -100);
        assert_eq!(parser.screen().scrollback(), 0);
        assert_ne!(parser.screen().contents(), live);
        assert!(parser.screen().contents().contains("five"));
    }

    #[test]
    fn alternate_screen_does_not_scroll_shell_history() {
        let mut parser = vt100::Parser::new(2, 20, 4);
        parser.process(b"one\r\ntwo\r\nthree\x1b[?1049hTUI");
        super::scroll_history(&mut parser, 5);
        assert_eq!(parser.screen().scrollback(), 0);
        parser.process(b"\x1b[?1049l");
        super::scroll_history(&mut parser, 5);
        assert_eq!(parser.screen().scrollback(), 1);
    }

    #[test]
    fn resolves_indexed_rgb_and_grayscale_colors() {
        assert_eq!(color(Color::Idx(16), 0), 0);
        assert_eq!(color(Color::Idx(231), 0), 0xffffff);
        assert_eq!(color(Color::Idx(232), 0), 0x080808);
        assert_eq!(color(Color::Idx(255), 0), 0xeeeeee);
        assert_eq!(color(Color::Rgb(1, 2, 3), 0), 0x010203);
        assert_eq!(color(Color::Default, FOREGROUND), FOREGROUND);
    }

    #[test]
    fn preserves_colors_attributes_wide_characters_and_blank_backgrounds() {
        let mut parser = vt100::Parser::new(3, 20, 0);
        parser.process(
            "\x1b[?25l\x1b[1;3;4;38;2;1;2;3;48;5;21m한\x1b[0m \x1b[41m \x1b[0m\x1b[7mX".as_bytes(),
        );
        let cells = cells(parser.screen());
        let first = &cells[0];
        assert_eq!((first.text.as_str(), first.width, first.col), ("한", 2, 0));
        assert_eq!((first.foreground, first.background), (0x010203, 0x0000ff));
        assert!(first.bold && first.italic && first.underline);
        assert!(!cells.iter().any(|cell| cell.col == 1));
        assert!(
            cells
                .iter()
                .any(|cell| cell.col == 3 && cell.background == PALETTE[1])
        );
        let inverse = cells.iter().find(|cell| cell.text == "X").unwrap();
        assert_eq!(
            (inverse.foreground, inverse.background),
            (BACKGROUND, FOREGROUND)
        );
    }

    #[test]
    fn restores_primary_screen_after_alternate_screen_and_hides_cursor() {
        let mut parser = vt100::Parser::new(3, 20, 0);
        parser.process(b"shell\x1b[?1049h\x1b[2J\x1b[HTUI\x1b[?25l");
        assert!(parser.screen().alternate_screen());
        assert!(!cells(parser.screen()).iter().any(|cell| cell.cursor));
        parser.process(b"\x1b[?1049l");
        assert!(!parser.screen().alternate_screen());
        assert!(parser.screen().contents().starts_with("shell"));
    }

    #[test]
    fn encodes_navigation_control_and_application_cursor_keys() {
        let key = |text| Keystroke::parse(text).unwrap();
        assert_eq!(encode_key(&key("up"), false).unwrap(), b"\x1b[A");
        assert_eq!(encode_key(&key("up"), true).unwrap(), b"\x1bOA");
        assert_eq!(encode_key(&key("ctrl-left"), true).unwrap(), b"\x1b[1;5D");
        assert_eq!(encode_key(&key("ctrl-c"), false).unwrap(), vec![3]);
        assert_eq!(encode_key(&key("shift-tab"), false).unwrap(), b"\x1b[Z");
        assert_eq!(encode_key(&key("alt-x"), false).unwrap(), b"\x1bx");
        assert_eq!(encode_key(&key("f12"), false).unwrap(), b"\x1b[24~");
        assert_eq!(encode_key(&key("f1"), false).unwrap(), b"\x1bOP");
        assert_eq!(encode_key(&key("shift-f5"), false).unwrap(), b"\x1b[15;2~");
        assert_eq!(encode_key(&key("ctrl-space"), false).unwrap(), vec![0]);
    }

    #[test]
    fn paste_normalizes_line_endings_and_supports_bracketed_mode() {
        let paste = prepare_paste("한글\r\nnext\rlast", true).unwrap();
        assert!(paste.multiline);
        assert_eq!(paste.bytes, "\x1b[200~한글\nnext\nlast\x1b[201~".as_bytes());
        assert_eq!(prepare_paste("a\nb", false).unwrap().bytes, b"a\rb");
        assert!(!prepare_paste("one line", false).unwrap().multiline);
    }

    #[test]
    fn paste_rejects_escape_control_sequences_and_large_payloads() {
        for text in ["\x1b[201~bad", "\x03", "\u{85}"] {
            assert!(prepare_paste(text, true).is_err());
        }
        assert!(prepare_paste(&"x".repeat(16385), false).is_err());
        assert!(prepare_paste("text\tcolumn", true).is_ok());
    }
}
