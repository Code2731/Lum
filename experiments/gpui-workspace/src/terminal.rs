use gpui_kit::*;
use vt100::{Color, Screen};

pub const FONT_SIZE: f32 = 14.;
pub const ROW_HEIGHT: f32 = 18.;
pub const BACKGROUND: u32 = 0x0d1117;
pub const FOREGROUND: u32 = 0xc9d1d9;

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
            let cursor = !screen.hide_cursor()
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
    if let Some(number) = match key.key.as_str() {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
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

#[cfg(test)]
mod tests {
    use super::{BACKGROUND, FOREGROUND, PALETTE, cells, color, encode_key};
    use gpui_kit::Keystroke;
    use vt100::Color;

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
        assert!(encode_key(&key("f12"), false).is_none());
    }
}
