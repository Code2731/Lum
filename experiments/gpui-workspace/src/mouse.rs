use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

pub fn wheel_uses_history(direct: bool, mode: Mode, shift: bool, scrollback: usize) -> bool {
    !direct || shift || scrollback > 0 || matches!(mode, Mode::None | Mode::Press)
}

#[cfg(test)]
mod history_routing_tests {
    use super::{Mode, wheel_uses_history};

    #[test]
    fn wheel_returns_to_live_output_before_tui_receives_it() {
        assert!(wheel_uses_history(true, Mode::AnyMotion, true, 0));
        assert!(wheel_uses_history(true, Mode::AnyMotion, false, 3));
        assert!(!wheel_uses_history(true, Mode::AnyMotion, false, 0));
        assert!(wheel_uses_history(false, Mode::AnyMotion, false, 0));
        assert!(wheel_uses_history(true, Mode::None, false, 0));
        assert!(wheel_uses_history(true, Mode::Press, false, 0));
    }
}

#[derive(Clone, Copy)]
pub enum Event {
    Down(u8),
    Up(u8),
    Move,
    Wheel(bool),
}

#[derive(Default)]
pub struct Reporter {
    pressed: Option<u8>,
    pressed_buttons: u8,
    last_motion: Option<(u16, u16, u8, u8)>,
    mode: Mode,
    encoding: Encoding,
}

impl Reporter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn pressed(&self) -> bool {
        self.pressed_buttons != 0
    }

    pub fn report(
        &mut self,
        mode: Mode,
        encoding: Encoding,
        event: Event,
        col: u16,
        row: u16,
        modifiers: u8,
    ) -> Option<Vec<u8>> {
        if mode != self.mode || encoding != self.encoding {
            self.reset();
            self.mode = mode;
            self.encoding = encoding;
        }
        if mode == Mode::None {
            return None;
        }
        let (button, release) = match event {
            Event::Down(button @ 0..=2) => {
                self.pressed = Some(button);
                self.pressed_buttons |= 1 << button;
                self.last_motion = Some((col, row, button + 32, modifiers));
                (button, false)
            }
            Event::Up(button) => {
                if button > 2 || self.pressed_buttons & (1 << button) == 0 {
                    return None;
                }
                self.pressed_buttons &= !(1 << button);
                if self.pressed == Some(button) {
                    self.pressed = if self.pressed_buttons == 0 {
                        None
                    } else {
                        Some(self.pressed_buttons.trailing_zeros() as u8)
                    };
                }
                self.last_motion = None;
                if mode == Mode::Press {
                    return None;
                }
                (button, true)
            }
            Event::Move => {
                if mode != Mode::AnyMotion
                    && !(mode == Mode::ButtonMotion && self.pressed.is_some())
                {
                    return None;
                }
                let button = self.pressed.unwrap_or(3) + 32;
                let motion = (col, row, button, modifiers);
                if self.last_motion == Some(motion) {
                    return None;
                }
                self.last_motion = Some(motion);
                (button, false)
            }
            Event::Wheel(up) if mode != Mode::Press => (if up { 64 } else { 65 }, false),
            _ => return None,
        };
        let modifiers = if mode == Mode::Press {
            0
        } else {
            modifiers & 28
        };
        let button = if release && encoding != Encoding::Sgr {
            3
        } else {
            button
        } + modifiers;
        let (col, row) = (col as u32 + 1, row as u32 + 1);
        match encoding {
            Encoding::Sgr => Some(
                format!(
                    "\x1b[<{button};{col};{row}{}",
                    if release { 'm' } else { 'M' }
                )
                .into_bytes(),
            ),
            Encoding::Default if col <= 223 && row <= 223 => Some(vec![
                27,
                b'[',
                b'M',
                button + 32,
                col as u8 + 32,
                row as u8 + 32,
            ]),
            Encoding::Utf8 if col <= 2015 && row <= 2015 => {
                let mut result = b"\x1b[M".to_vec();
                for value in [button as u32 + 32, col + 32, row + 32] {
                    let mut buffer = [0; 4];
                    result.extend_from_slice(
                        char::from_u32(value)?.encode_utf8(&mut buffer).as_bytes(),
                    );
                }
                Some(result)
            }
            _ => None,
        }
    }
}

pub struct Grid {
    pub width: f32,
    pub height: f32,
    pub cell_width: f32,
    pub rows: u16,
    pub cols: u16,
}

#[derive(Default)]
pub struct Wheel {
    remainder: f32,
}

impl Wheel {
    pub fn reset(&mut self) {
        self.remainder = 0.;
    }
    pub fn consume(&mut self, delta: f32) -> i32 {
        if !delta.is_finite() {
            return 0;
        }
        self.remainder = (self.remainder + delta).clamp(-32., 32.);
        let steps = self.remainder.trunc() as i32;
        self.remainder -= steps as f32;
        steps
    }
}

impl Grid {
    pub fn cell(&self, x: f32, y: f32, clamp: bool) -> Option<(u16, u16)> {
        let width = self.width.min(self.cols as f32 * self.cell_width);
        let height = self
            .height
            .min(self.rows as f32 * crate::terminal::ROW_HEIGHT);
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || self.cell_width <= 0.
            || !self.cell_width.is_finite()
            || width <= 0.
            || height <= 0.
        {
            return None;
        }
        if !clamp && (x < 0. || y < 0. || x >= width || y >= height) {
            return None;
        }
        let last_col = (width / self.cell_width).ceil().min(self.cols as f32) - 1.;
        let last_row = (height / crate::terminal::ROW_HEIGHT)
            .ceil()
            .min(self.rows as f32)
            - 1.;
        let col = (x.max(0.) / self.cell_width).floor().min(last_col) as u16;
        let row = (y.max(0.) / crate::terminal::ROW_HEIGHT)
            .floor()
            .min(last_row) as u16;
        Some((col, row))
    }
}

#[cfg(test)]
mod tests {
    use super::{Encoding, Event, Grid, Mode, Reporter, Wheel};

    #[test]
    fn parser_requested_modes_enable_and_disable_reporting() {
        let mut parser = vt100::Parser::new(24, 80, 0);
        let mut reporter = Reporter::default();
        parser.process(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(parser.screen().mouse_protocol_mode(), Mode::ButtonMotion);
        assert_eq!(parser.screen().mouse_protocol_encoding(), Encoding::Sgr);
        assert!(
            reporter
                .report(
                    parser.screen().mouse_protocol_mode(),
                    parser.screen().mouse_protocol_encoding(),
                    Event::Down(0),
                    0,
                    0,
                    0
                )
                .is_some()
        );
        assert!(
            reporter
                .report(Mode::ButtonMotion, Encoding::Sgr, Event::Move, 0, 0, 0)
                .is_none()
        );
        parser.process(b"\x1b[?1002l\x1b[?1006l");
        assert!(
            reporter
                .report(
                    parser.screen().mouse_protocol_mode(),
                    parser.screen().mouse_protocol_encoding(),
                    Event::Move,
                    1,
                    0,
                    0
                )
                .is_none()
        );
        assert!(!reporter.pressed());
    }

    #[test]
    fn releasing_one_button_keeps_other_button_pressed() {
        let mut reporter = Reporter::default();
        reporter.report(Mode::ButtonMotion, Encoding::Sgr, Event::Down(0), 0, 0, 0);
        reporter.report(Mode::ButtonMotion, Encoding::Sgr, Event::Down(2), 0, 0, 0);
        reporter.report(Mode::ButtonMotion, Encoding::Sgr, Event::Up(2), 0, 0, 0);
        assert!(reporter.pressed());
        assert_eq!(
            reporter
                .report(Mode::ButtonMotion, Encoding::Sgr, Event::Move, 1, 0, 0)
                .unwrap(),
            b"\x1b[<32;2;1M"
        );
        reporter.report(Mode::ButtonMotion, Encoding::Sgr, Event::Up(0), 1, 0, 0);
        assert!(!reporter.pressed());
    }

    #[test]
    fn wheel_accumulates_fractional_input_and_caps_bursts() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.consume(0.4), 0);
        assert_eq!(wheel.consume(0.7), 1);
        assert_eq!(wheel.consume(-1.2), -1);
        assert_eq!(wheel.consume(1000.), 32);
        assert_eq!(wheel.consume(f32::NAN), 0);
        wheel.reset();
        assert_eq!(wheel.consume(-0.2), 0);
    }

    #[test]
    fn sgr_reports_buttons_release_and_modifiers() {
        let mut reporter = Reporter::default();
        assert_eq!(
            reporter
                .report(Mode::PressRelease, Encoding::Sgr, Event::Down(2), 4, 6, 12)
                .unwrap(),
            b"\x1b[<14;5;7M"
        );
        assert_eq!(
            reporter
                .report(Mode::PressRelease, Encoding::Sgr, Event::Up(2), 4, 6, 0)
                .unwrap(),
            b"\x1b[<2;5;7m"
        );
        assert!(!reporter.pressed());
        assert!(
            reporter
                .report(Mode::PressRelease, Encoding::Sgr, Event::Up(2), 4, 6, 0)
                .is_none()
        );
    }

    #[test]
    fn modes_gate_motion_and_deduplicate_cells() {
        let mut reporter = Reporter::default();
        assert!(
            reporter
                .report(Mode::ButtonMotion, Encoding::Sgr, Event::Move, 0, 0, 0)
                .is_none()
        );
        reporter.report(Mode::ButtonMotion, Encoding::Sgr, Event::Down(0), 0, 0, 0);
        assert_eq!(
            reporter
                .report(Mode::ButtonMotion, Encoding::Sgr, Event::Move, 1, 0, 0)
                .unwrap(),
            b"\x1b[<32;2;1M"
        );
        assert!(
            reporter
                .report(Mode::ButtonMotion, Encoding::Sgr, Event::Move, 1, 0, 0)
                .is_none()
        );
        assert_eq!(
            reporter
                .report(Mode::AnyMotion, Encoding::Sgr, Event::Move, 2, 0, 0)
                .unwrap(),
            b"\x1b[<35;3;1M"
        );
        assert!(
            reporter
                .report(Mode::None, Encoding::Sgr, Event::Down(0), 0, 0, 0)
                .is_none()
        );
    }

    #[test]
    fn x10_only_reports_unmodified_presses() {
        let mut reporter = Reporter::default();
        assert_eq!(
            reporter
                .report(Mode::Press, Encoding::Default, Event::Down(0), 0, 0, 28)
                .unwrap(),
            b"\x1b[M !!"
        );
        assert!(
            reporter
                .report(Mode::Press, Encoding::Default, Event::Up(0), 0, 0, 0)
                .is_none()
        );
        assert!(
            reporter
                .report(Mode::Press, Encoding::Default, Event::Wheel(true), 0, 0, 0)
                .is_none()
        );
    }

    #[test]
    fn legacy_release_and_coordinate_limits_do_not_wrap() {
        let mut reporter = Reporter::default();
        reporter.report(
            Mode::PressRelease,
            Encoding::Default,
            Event::Down(1),
            0,
            0,
            0,
        );
        assert_eq!(
            reporter
                .report(Mode::PressRelease, Encoding::Default, Event::Up(1), 0, 0, 0)
                .unwrap(),
            b"\x1b[M#!!"
        );
        assert!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Default,
                    Event::Wheel(true),
                    223,
                    0,
                    0
                )
                .is_none()
        );
        assert!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Default,
                    Event::Wheel(true),
                    222,
                    0,
                    0
                )
                .is_some()
        );
        assert!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Utf8,
                    Event::Wheel(true),
                    300,
                    0,
                    0
                )
                .is_some()
        );
        assert!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Utf8,
                    Event::Wheel(true),
                    2015,
                    0,
                    0
                )
                .is_none()
        );
    }

    #[test]
    fn wheel_reports_both_directions_without_release() {
        let mut reporter = Reporter::default();
        assert_eq!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Sgr,
                    Event::Wheel(true),
                    0,
                    0,
                    0
                )
                .unwrap(),
            b"\x1b[<64;1;1M"
        );
        assert_eq!(
            reporter
                .report(
                    Mode::PressRelease,
                    Encoding::Sgr,
                    Event::Wheel(false),
                    0,
                    0,
                    16
                )
                .unwrap(),
            b"\x1b[<81;1;1M"
        );
    }

    #[test]
    fn grid_uses_local_coordinates_and_rejects_padding() {
        let grid = Grid {
            width: 105.,
            height: 90.,
            cell_width: 10.,
            rows: 5,
            cols: 10,
        };
        assert_eq!(grid.cell(15., 40., false), Some((1, 2)));
        assert!(grid.cell(101., 20., false).is_none());
        assert!(grid.cell(-1., 20., false).is_none());
        assert_eq!(grid.cell(200., -10., true), Some((9, 0)));
        assert!(grid.cell(f32::NAN, 0., true).is_none());
    }
}
