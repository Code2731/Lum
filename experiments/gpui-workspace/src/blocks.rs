use std::collections::VecDeque;
use std::sync::Arc;

const MAX_BLOCKS: usize = 200;
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

fn decode_command(params: &[&[u8]]) -> String {
    if let Some(encoded) = params
        .first()
        .and_then(|part| part.strip_prefix(b"lumhex:"))
    {
        if encoded.len() % 2 != 0 || encoded.len() > 480 {
            return String::new();
        }
        let bytes: Option<Vec<u8>> = encoded
            .chunks_exact(2)
            .map(|pair| {
                let digit = |b: u8| (b as char).to_digit(16).map(|v| v as u8);
                Some(digit(pair[0])? * 16 + digit(pair[1])?)
            })
            .collect();
        let Some(mut bytes) = bytes else {
            return String::new();
        };
        let truncated = params.get(1).copied() == Some(b"truncated");
        while truncated && std::str::from_utf8(&bytes).is_err() && !bytes.is_empty() {
            if std::str::from_utf8(&bytes)
                .unwrap_err()
                .error_len()
                .is_some()
            {
                return String::new();
            }
            bytes.pop();
        }
        let Ok(command) = String::from_utf8(bytes) else {
            return String::new();
        };
        return if truncated {
            format!("{command}…")
        } else {
            command
        };
    }
    params
        .iter()
        .map(|part| String::from_utf8_lossy(part))
        .collect::<Vec<_>>()
        .join(";")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBlock {
    pub command: String,
    pub output: String,
    pub exit_code: Option<i32>,
    pub success: Option<bool>,
    pub truncated: bool,
}

#[derive(Default)]
struct State {
    draft: Option<CommandBlock>,
    completed: VecDeque<Arc<CommandBlock>>,
    revision: u64,
    powershell_integration: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct BlockSummary {
    pub command: String,
    pub exit_code: Option<i32>,
    pub block: Arc<CommandBlock>,
}

impl PartialEq for BlockSummary {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.block, &other.block)
    }
}
impl Eq for BlockSummary {}

impl BlockSummary {
    pub fn display(&self) -> String {
        let status = match self.exit_code {
            Some(0) => "성공".to_string(),
            Some(code) => format!("실패 ({code})"),
            None => match self.block.success {
                Some(true) => "성공 (종료 코드 없음)".to_string(),
                Some(false) => "실패 (종료 코드 없음)".to_string(),
                None => "종료 상태 없음".to_string(),
            },
        };
        format!("{status} · {}", self.command)
    }
}

impl vte::Perform for State {
    fn print(&mut self, ch: char) {
        if let Some(draft) = self.draft.as_mut() {
            if draft.truncated {
                return;
            }
            if draft.output.len() + ch.len_utf8() <= MAX_OUTPUT_BYTES {
                draft.output.push(ch);
            } else {
                draft.truncated = true;
            }
        }
    }

    fn execute(&mut self, byte: u8) {
        if matches!(byte, b'\n' | b'\t') {
            self.print(char::from(byte));
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        if params.len() == 4 && params[0] == b"1337" && params[1] == b"LUM" && params[2] == b"PS" {
            match params[3] {
                b"ready" => self.powershell_integration = Some(true),
                b"failed" => self.powershell_integration = Some(false),
                _ => {}
            }
            return;
        }
        if params.first().copied() != Some(b"133".as_slice()) {
            return;
        }
        match params.get(1).copied() {
            Some(b"A") => self.draft = None,
            Some(b"C") => {
                let command = decode_command(&params[2..]);
                self.draft = Some(CommandBlock {
                    command,
                    output: String::new(),
                    exit_code: None,
                    success: None,
                    truncated: false,
                });
            }
            Some(b"D") => {
                if let Some(mut block) = self.draft.take() {
                    block.exit_code = params
                        .get(2)
                        .and_then(|value| std::str::from_utf8(value).ok())
                        .and_then(|value| value.parse().ok());
                    block.success = block
                        .exit_code
                        .map(|code| code == 0)
                        .or_else(|| match params.get(2).copied() {
                            Some(b"lum-ok") => Some(true),
                            Some(b"lum-fail") => Some(false),
                            _ => None,
                        });
                    if self.completed.len() == MAX_BLOCKS {
                        self.completed.pop_front();
                    }
                    self.completed.push_back(Arc::new(block));
                    self.revision = self.revision.saturating_add(1);
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct BlockTracker {
    parser: vte::Parser,
    state: State,
}

impl BlockTracker {
    pub fn powershell_integration(&self) -> Option<bool> {
        self.state.powershell_integration
    }
    pub fn feed(&mut self, data: &[u8]) {
        for &byte in data {
            self.parser.advance(&mut self.state, byte);
        }
    }

    pub fn completed(&self) -> &VecDeque<Arc<CommandBlock>> {
        &self.state.completed
    }

    pub fn revision(&self) -> u64 {
        self.state.revision
    }

    pub fn recent_summaries(&self, limit: usize) -> Vec<BlockSummary> {
        self.state
            .completed
            .iter()
            .rev()
            .take(limit)
            .map(|block| {
                let mut chars = block.command.chars();
                let command: String = chars
                    .by_ref()
                    .take(160)
                    .map(|ch| if ch.is_control() { ' ' } else { ch })
                    .collect();
                let command = if command.is_empty() {
                    "명령 정보 없음".into()
                } else if chars.next().is_some() {
                    format!("{command}…")
                } else {
                    command
                };
                BlockSummary {
                    command,
                    exit_code: block.exit_code,
                    block: block.clone(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integration_status_accepts_only_exact_signals() {
        let mut tracker = BlockTracker::default();
        for byte in b"\x1b]1337;LUM;PS;ready\x07" {
            tracker.feed(&[*byte]);
        }
        assert_eq!(tracker.powershell_integration(), Some(true));
        tracker.feed(b"\x1b]1337;LUM;PS;failed;extra\x07");
        assert_eq!(tracker.powershell_integration(), Some(true));
        tracker.feed(b"\x1b]1337;LUM;PS;failed\x1b\\");
        assert_eq!(tracker.powershell_integration(), Some(false));
    }

    #[test]
    fn encoded_commands_are_bounded_and_cannot_inject_markers() {
        assert_eq!(
            decode_command(&[b"lumhex:ED959CEAB880203B1B07"]),
            "한글 ;\u{1b}\u{7}"
        );
        assert_eq!(decode_command(&[b"lumhex:61ED95", b"truncated"]), "a…");
        assert_eq!(decode_command(&[b"lumhex:GG"]), "");
        assert_eq!(decode_command(&[b"lumhex:FF", b"truncated"]), "");
        assert_eq!(decode_command(&[b"echo", b"safe"]), "echo;safe");
    }

    #[test]
    fn reads_split_markers_unicode_and_both_terminators() {
        let mut tracker = BlockTracker::default();
        let data = "\x1b]133;C;echo 한글;tail\x07\x1b[31m한글\x1b[0m\r\n\x1b]133;D;7\x1b\\";
        for byte in data.as_bytes() {
            tracker.feed(&[*byte]);
        }
        let block = tracker.completed().front().unwrap();
        assert_eq!(block.command, "echo 한글;tail");
        assert_eq!(block.output, "한글\n");
        assert_eq!(block.exit_code, Some(7));
        assert_eq!(block.success, Some(false));
    }

    #[test]
    fn ignores_unrelated_markers_and_discards_incomplete_drafts() {
        let mut tracker = BlockTracker::default();
        tracker.feed(b"\x1b]133;D;0\x07\x1b]133;C;discard\x07text\x1b]133;A\x07\x1b]0;title\x07");
        assert!(tracker.completed().is_empty());
    }

    #[test]
    fn limits_output_and_history() {
        let mut tracker = BlockTracker::default();
        tracker.feed(b"\x1b]133;C;large\x07");
        tracker.feed(&vec![b'x'; MAX_OUTPUT_BYTES + 1]);
        tracker.feed(b"\x1b]133;D;bad\x07");
        assert!(tracker.completed().front().unwrap().truncated);
        assert_eq!(
            tracker.completed().front().unwrap().output.len(),
            MAX_OUTPUT_BYTES
        );
        assert_eq!(tracker.completed().front().unwrap().exit_code, None);
        for _ in 0..MAX_BLOCKS {
            tracker.feed(b"\x1b]133;C;x\x07\x1b]133;D;0\x07");
        }
        assert_eq!(tracker.completed().len(), MAX_BLOCKS);
        assert_eq!(tracker.completed().front().unwrap().command, "x");
        assert_eq!(tracker.revision(), MAX_BLOCKS as u64 + 1);
    }

    #[test]
    fn summaries_are_recent_bounded_and_distinguish_unknown_status() {
        let mut tracker = BlockTracker::default();
        tracker
            .feed(b"\x1b]133;C;first\x07\x1b]133;D;0\x07\x1b]133;C;second\x07\x1b]133;D;bad\x07");
        let summaries = tracker.recent_summaries(1);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].display(), "종료 상태 없음 · second");
        assert_eq!(tracker.recent_summaries(2)[1].display(), "성공 · first");
        let command = "한".repeat(180);
        tracker.feed(format!("\x1b]133;C;{command}\x07\x1b]133;D;2\x07").as_bytes());
        let summary = tracker.recent_summaries(1).pop().unwrap();
        assert_eq!(summary.command.chars().count(), 161);
        assert!(summary.command.ends_with('…'));
        assert!(summary.display().starts_with("실패 (2)"));
        assert_eq!(tracker.recent_summaries(1), tracker.recent_summaries(1));
    }

    #[test]
    fn powershell_boolean_status_never_invents_exit_codes() {
        let mut tracker = BlockTracker::default();
        tracker.feed(
            b"\x1b]133;C;one\x07\x1b]133;D;lum-ok\x07\x1b]133;C;two\x07\x1b]133;D;lum-fail\x07",
        );
        let summaries = tracker.recent_summaries(2);
        assert_eq!(summaries[0].display(), "실패 (종료 코드 없음) · two");
        assert_eq!(summaries[1].display(), "성공 (종료 코드 없음) · one");
        assert!(
            tracker
                .completed()
                .iter()
                .all(|block| block.exit_code.is_none())
        );
    }

    #[test]
    fn truncation_never_inserts_later_text_after_a_wide_character() {
        let mut tracker = BlockTracker::default();
        tracker.feed(b"\x1b]133;C;x\x07");
        tracker.feed(&vec![b'x'; MAX_OUTPUT_BYTES - 1]);
        tracker.feed("한z\x1b]133;D;0\x07".as_bytes());
        let block = tracker.completed().front().unwrap();
        assert!(block.truncated);
        assert_eq!(block.output.len(), MAX_OUTPUT_BYTES - 1);
        assert!(!block.output.ends_with('z'));
    }
}
