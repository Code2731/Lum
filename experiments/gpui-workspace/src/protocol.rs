pub struct Responder {
    screen: vt100::Parser,
    sequences: vte::Parser,
}

impl Responder {
    pub fn new(rows: u16, cols: u16) -> Self {
        Self {
            screen: vt100::Parser::new(rows, cols, 0),
            sequences: vte::Parser::new(),
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.screen.set_size(rows, cols);
    }

    pub fn process(&mut self, data: &[u8]) -> Vec<u8> {
        let mut replies = Vec::new();
        for byte in data {
            self.screen.process(&[*byte]);
            let mut query = Query {
                cursor: self.screen.screen().cursor_position(),
                replies: &mut replies,
            };
            self.sequences.advance(&mut query, *byte);
        }
        replies
    }
}

struct Query<'a> {
    cursor: (u16, u16),
    replies: &'a mut Vec<u8>,
}

impl vte::Perform for Query<'_> {
    fn csi_dispatch(
        &mut self,
        params: &vte::Params,
        intermediates: &[u8],
        ignore: bool,
        action: char,
    ) {
        if ignore || action != 'n' {
            return;
        }
        let mut params = params.iter();
        let Some(&[parameter]) = params.next() else {
            return;
        };
        if params.next().is_some() {
            return;
        }
        match (intermediates, parameter) {
            ([], 5) => self.replies.extend_from_slice(b"\x1b[0n"),
            ([], 6) | ([b'?'], 6) => {
                let private = if intermediates.is_empty() { "" } else { "?" };
                let (row, col) = self.cursor;
                self.replies.extend_from_slice(
                    format!("\x1b[{private}{};{}R", row + 1, col + 1).as_bytes(),
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Responder;

    #[test]
    fn reports_cursor_at_each_query_including_split_sequences() {
        let mut responder = Responder::new(24, 80);
        assert!(responder.process(b"\x1b[4;7H\x1b[6").is_empty());
        assert_eq!(
            responder.process(b"nX\x1b[6n\x1b[5n\x1b[?6n"),
            b"\x1b[4;7R\x1b[4;8R\x1b[0n\x1b[?4;8R"
        );
    }

    #[test]
    fn ignores_query_like_text_in_valid_osc_and_dcs_strings() {
        let mut responder = Responder::new(24, 80);
        assert!(
            responder
                .process(b"\x1b]0;title[6n\x07\x1bPqdata[6n\x1b\\")
                .is_empty()
        );
        assert_eq!(responder.process(b"\x1b[6n"), b"\x1b[1;1R");
    }

    #[test]
    fn tracks_wide_text_alternate_screen_and_resize() {
        let mut responder = Responder::new(24, 80);
        assert_eq!(responder.process("한\x1b[6n".as_bytes()), b"\x1b[1;3R");
        assert_eq!(
            responder.process(b"\x1b[?1049h\x1b[2;3H\x1b[6n"),
            b"\x1b[2;3R"
        );
        assert_eq!(responder.process(b"\x1b[?1049l\x1b[6n"), b"\x1b[1;3R");
        responder.resize(5, 10);
        assert_eq!(responder.process(b"\x1b[99;99H\x1b[6n"), b"\x1b[5;10R");
    }
}
