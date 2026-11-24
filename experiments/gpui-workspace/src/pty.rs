use anyhow::{Context, Result};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex};

pub enum PtyEvent {
    Output(Vec<u8>),
    Error(String),
    Exited,
}

pub struct PtySession {
    pub events: Receiver<PtyEvent>,
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn Child + Send + Sync>,
    responder: Arc<Mutex<crate::protocol::Responder>>,
    input_bytes: usize,
}

fn integration_requested_for(
    windows: bool,
    args: impl Iterator<Item = String>,
    value: Option<&str>,
) -> bool {
    windows
        && (value == Some("1")
            || args
                .into_iter()
                .any(|arg| arg == "--powershell-integration"))
}

pub fn powershell_integration_requested() -> bool {
    let value = std::env::var("LUM_GPUI_POWERSHELL_INTEGRATION").ok();
    integration_requested_for(cfg!(windows), std::env::args(), value.as_deref())
}

impl PtySession {
    #[cfg(all(test, windows))]
    pub fn start_selection_test_fixture() -> Result<Self> {
        let mut command = CommandBuilder::new("powershell.exe");
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NoExit",
            "-Command",
            "Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing",
        ]);
        Self::start_command(command)
    }

    pub fn start() -> Result<Self> {
        #[cfg(windows)]
        let command = {
            let mut command = CommandBuilder::new("powershell.exe");
            if powershell_integration_requested() {
                if std::env::args().any(|arg| arg == "--smoke-shell-integration") {
                    let script = format!(
                        "Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; {}",
                        include_str!("powershell_integration.ps1")
                    );
                    command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", &script]);
                } else {
                    command.args([
                        "-NoExit",
                        "-Command",
                        include_str!("powershell_integration.ps1"),
                    ]);
                }
            }
            command
        };
        #[cfg(not(windows))]
        let command =
            CommandBuilder::new(std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()));
        Self::start_command(command)
    }

    fn start_command(command: CommandBuilder) -> Result<Self> {
        let pair = native_pty_system().openpty(size(100, 24))?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let mut reader = pair.master.try_clone_reader()?;
        let child = pair
            .slave
            .spawn_command(command)
            .context("셸을 시작하지 못했습니다")?;
        drop(pair.slave);
        let (tx, events) = sync_channel(128);
        let response_writer = writer.clone();
        let responder = Arc::new(Mutex::new(crate::protocol::Responder::new(24, 100)));
        let reader_responder = responder.clone();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => {
                        let _ = tx.send(PtyEvent::Exited);
                        break;
                    }
                    Ok(count) => {
                        // UI 폴링 전에 질의에 응답해 ConPTY 초기화와 resize 교착을 피한다.
                        let replies = reader_responder.lock().unwrap().process(&buffer[..count]);
                        if !replies.is_empty() {
                            if let Ok(mut writer) = response_writer.lock() {
                                let _ = writer.write_all(&replies);
                                let _ = writer.flush();
                            }
                        }
                        // 수신자가 닫혀도 파이프를 비워 ConPTY 종료 교착을 피한다.
                        let _ = tx.send(PtyEvent::Output(buffer[..count].to_vec()));
                    }
                    Err(error) => {
                        let _ = tx.send(PtyEvent::Error(error.to_string()));
                        break;
                    }
                }
            }
        });
        Ok(Self {
            master: pair.master,
            writer,
            child,
            events,
            responder,
            input_bytes: 0,
        })
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| anyhow::anyhow!("PTY 입력 잠금 오류"))?;
        writer.write_all(data)?;
        writer.flush()?;
        self.input_bytes += data.len();
        Ok(())
    }

    pub fn input_bytes(&self) -> usize {
        self.input_bytes
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.resize(size(cols, rows))?;
        self.responder
            .lock()
            .map_err(|_| anyhow::anyhow!("PTY 화면 잠금 오류"))?
            .resize(rows, cols);
        Ok(())
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.process_id()
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[cfg(windows)]
    #[test]
    fn two_isolated_pty_sessions_keep_output_and_resize_separate() {
        let mut first = PtySession::start_selection_test_fixture().unwrap();
        let mut second = PtySession::start_selection_test_fixture().unwrap();
        let first_pid = first.pid().expect("첫 셸 PID 없음");
        let second_pid = second.pid().expect("두 번째 셸 PID 없음");
        assert_ne!(first_pid, second_pid);
        first
            .write(b"Write-Output ('LUM_FIRST_'+'ONLY')\r")
            .unwrap();
        second
            .write(b"Write-Output ('LUM_SECOND_'+'ONLY')\r")
            .unwrap();
        first.resize(80, 20).unwrap();
        assert_eq!(first.pid(), Some(first_pid));
        assert_eq!(second.pid(), Some(second_pid));
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut output = [Vec::new(), Vec::new()];
        while Instant::now() < deadline {
            for (index, session) in [&mut first, &mut second].into_iter().enumerate() {
                match session.events.recv_timeout(Duration::from_millis(100)) {
                    Ok(PtyEvent::Output(data)) => output[index].extend(data),
                    Ok(PtyEvent::Error(error)) => panic!("PTY {index}: {error}"),
                    Ok(PtyEvent::Exited) => panic!("PTY {index}가 조기에 종료됨"),
                    Err(_) => {}
                }
            }
            if String::from_utf8_lossy(&output[0]).contains("LUM_FIRST_ONLY")
                && String::from_utf8_lossy(&output[1]).contains("LUM_SECOND_ONLY")
            {
                break;
            }
        }
        let first_output = String::from_utf8_lossy(&output[0]);
        let second_output = String::from_utf8_lossy(&output[1]);
        assert!(
            first_output.contains("LUM_FIRST_ONLY"),
            "첫 셸 출력 없음: {first_output}"
        );
        assert!(
            second_output.contains("LUM_SECOND_ONLY"),
            "두 번째 셸 출력 없음: {second_output}"
        );
        assert!(!first_output.contains("LUM_SECOND_ONLY"));
        assert!(!second_output.contains("LUM_FIRST_ONLY"));
    }

    #[test]
    fn powershell_integration_requires_explicit_windows_opt_in() {
        let args = |items: &[&str]| {
            items
                .iter()
                .map(|item| item.to_string())
                .collect::<Vec<_>>()
                .into_iter()
        };
        assert!(!integration_requested_for(true, args(&[]), None));
        assert!(!integration_requested_for(true, args(&[]), Some("0")));
        assert!(integration_requested_for(true, args(&[]), Some("1")));
        assert!(integration_requested_for(
            true,
            args(&["--powershell-integration"]),
            None
        ));
        assert!(!integration_requested_for(
            false,
            args(&["--powershell-integration"]),
            Some("1")
        ));
    }

    #[cfg(windows)]
    #[test]
    fn opt_in_powershell_integration_captures_public_but_not_rejected_commands() {
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        let cases: Vec<_> = shells
            .into_iter()
            .flat_map(|shell| [0, 1, 2].into_iter().map(move |mode| (shell.clone(), mode)))
            .collect();
        for (shell, mode) in cases {
            let handler = match mode {
                0 => {
                    "Set-PSReadLineOption -AddToHistoryHandler { param($line) return $line -notmatch 'LUM_PRIVATE' };"
                }
                1 => {
                    "Set-PSReadLineOption -AddToHistoryHandler { param($line) if ($line -match 'LUM_PRIVATE') { return [Microsoft.PowerShell.AddToHistoryOption]::MemoryOnly }; return [Microsoft.PowerShell.AddToHistoryOption]::MemoryAndFile };"
                }
                _ => "",
            };
            let setup = format!(
                r#"Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; {handler} $global:LASTEXITCODE=42; function global:prompt {{ "ORIGINAL:$?;LAST:$global:LASTEXITCODE>" }}; {}"#,
                include_str!("powershell_integration.ps1")
            );
            let mut command = CommandBuilder::new(&shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", &setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut tracker = crate::blocks::BlockTracker::default();
            let mut output = Vec::new();
            let mut wait_for = |session: &mut PtySession,
                                tracker: &mut crate::blocks::BlockTracker,
                                needle: &str| {
                output.clear();
                let deadline = Instant::now() + Duration::from_secs(20);
                while Instant::now() < deadline {
                    match session.events.recv_timeout(Duration::from_millis(200)) {
                        Ok(PtyEvent::Output(data)) => {
                            output.extend_from_slice(&data);
                            tracker.feed(&data);
                        }
                        Ok(PtyEvent::Error(error)) => panic!("{error}"),
                        Ok(PtyEvent::Exited) => panic!("시험 셸이 조기에 종료됨"),
                        Err(_) => {}
                    }
                    if String::from_utf8_lossy(&output).contains(needle) {
                        return;
                    }
                }
                panic!("셸 응답 시간 초과: {:?}", String::from_utf8_lossy(&output));
            };
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:42>");
            assert_eq!(tracker.powershell_integration(), Some(true));
            session.write(b"Write-Output ('LUM_'+'VISIBLE')\r").unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:42>");
            assert_eq!(tracker.completed().len(), 1);
            let block = &tracker.completed()[0];
            assert_eq!(block.command, "Write-Output ('LUM_'+'VISIBLE')");
            assert!(block.output.contains("LUM_VISIBLE"));
            assert_eq!(block.exit_code, None);
            assert_eq!(block.success, Some(true));
            session
                .write(b"Write-Output 'password=LUM_PRIVATE'\r")
                .unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:42>");
            assert_eq!(
                tracker.completed().len(),
                1,
                "기록 거부 명령은 수집하면 안 됩니다"
            );
            session
                .write(b"Write-Error ('LUM_'+'FAIL') -ErrorAction SilentlyContinue\r")
                .unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:False;LAST:42>");
            assert_eq!(tracker.completed().len(), 2);
            assert!(tracker.completed()[1].command.contains("Write-Error"));
            assert_eq!(tracker.completed()[1].success, Some(false));
            assert_eq!(tracker.completed()[1].exit_code, None);
            session.write("Write-Output '한글'\r".as_bytes()).unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:42>");
            assert_eq!(tracker.completed().len(), 3);
            assert_eq!(tracker.completed()[2].command, "Write-Output '한글'");
            assert!(tracker.completed()[2].output.contains("한글"));
            assert_eq!(tracker.completed()[2].success, Some(true));
            session.write(b"cmd /c exit 7\r").unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:False;LAST:7>");
            assert_eq!(tracker.completed().len(), 4);
            assert_eq!(tracker.completed()[3].success, Some(false));
            assert_eq!(tracker.completed()[3].exit_code, None);
            session
                .write(b"if ($true) {\rWrite-Output ('LUM_'+'MULTILINE')\r}\r")
                .unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:7>");
            assert_eq!(tracker.completed().len(), 5);
            assert!(tracker.completed()[4].command.contains('\n'));
            assert!(tracker.completed()[4].output.contains("LUM_MULTILINE"));
            assert_eq!(tracker.completed()[4].success, Some(true));
            let long = format!("Write-Output '{}한글'", "a".repeat(225));
            session.write(format!("{long}\r").as_bytes()).unwrap();
            wait_for(&mut session, &mut tracker, "ORIGINAL:True;LAST:7>");
            assert_eq!(tracker.completed().len(), 6);
            let short = &tracker.completed()[5].command;
            assert!(short.ends_with('…'));
            assert!(long.starts_with(short.trim_end_matches('…')));
            assert!(!short.contains('\u{fffd}'));
        }
    }

    #[cfg(windows)]
    #[test]
    fn powershell_integration_reports_setup_failure() {
        let setup = format!(
            "function Import-Module {{ throw 'fixture' }}; {}",
            include_str!("powershell_integration.ps1")
        );
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            let mut command = CommandBuilder::new(shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", &setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut tracker = crate::blocks::BlockTracker::default();
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline && tracker.powershell_integration().is_none() {
                match session.events.recv_timeout(Duration::from_millis(200)) {
                    Ok(PtyEvent::Output(data)) => tracker.feed(&data),
                    Ok(PtyEvent::Error(error)) => panic!("{error}"),
                    Ok(PtyEvent::Exited) => panic!("시험 셸이 조기에 종료됨"),
                    Err(_) => {}
                }
            }
            assert_eq!(tracker.powershell_integration(), Some(false));
            session.write(b"Write-Output ('LUM_'+'ALIVE')\r").unwrap();
            let mut output = Vec::new();
            while Instant::now() < deadline {
                if let Ok(PtyEvent::Output(data)) =
                    session.events.recv_timeout(Duration::from_millis(200))
                {
                    output.extend(data);
                }
                if String::from_utf8_lossy(&output).contains("LUM_ALIVE") {
                    break;
                }
            }
            assert!(
                String::from_utf8_lossy(&output).contains("LUM_ALIVE"),
                "연결 실패 후 셸 응답 없음: {:?}",
                String::from_utf8_lossy(&output)
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn powershell_integration_rolls_back_partial_install() {
        let script = include_str!("powershell_integration.ps1").replace(
            "[Console]::Write(([char]27) + ']1337;LUM;PS;ready' + ([char]7))",
            "throw 'fixture after installation'",
        );
        let setup = format!(
            r#"Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; Set-PSReadLineOption -AddToHistoryHandler {{ param($line) return $false }}; function global:prompt {{ 'ORIGINAL_PROMPT>' }}; {script}"#
        );
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            let mut command = CommandBuilder::new(shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", &setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut tracker = crate::blocks::BlockTracker::default();
            let mut output = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline {
                if let Ok(PtyEvent::Output(data)) =
                    session.events.recv_timeout(Duration::from_millis(200))
                {
                    tracker.feed(&data);
                    output.extend(data);
                }
                if tracker.powershell_integration() == Some(false)
                    && String::from_utf8_lossy(&output).contains("ORIGINAL_PROMPT>")
                {
                    break;
                }
            }
            assert_eq!(tracker.powershell_integration(), Some(false));
            assert!(String::from_utf8_lossy(&output).contains("ORIGINAL_PROMPT>"));
            output.clear();
            session.write(b"[Console]::WriteLine(('LUM_'+'RESTORED:')+[object]::ReferenceEquals((Get-PSReadLineOption).AddToHistoryHandler,$global:lum_previous_history_handler))\r").unwrap();
            while Instant::now() < deadline {
                if let Ok(PtyEvent::Output(data)) =
                    session.events.recv_timeout(Duration::from_millis(200))
                {
                    tracker.feed(&data);
                    output.extend(data);
                }
                if String::from_utf8_lossy(&output).contains("LUM_RESTORED:True")
                    && String::from_utf8_lossy(&output).contains("ORIGINAL_PROMPT>")
                {
                    break;
                }
            }
            assert!(String::from_utf8_lossy(&output).contains("LUM_RESTORED:True"));
            assert!(tracker.completed().is_empty());
        }
    }

    #[cfg(windows)]
    #[test]
    fn interactive_prompt_probe_preserves_success_and_failure() {
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            // 사용자 프로필을 읽지 않는 자식 셸에서만 프롬프트 래퍼를 시험한다.
            let setup = r#"Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; $global:LASTEXITCODE=42; $global:lum_original_prompt={"ORIGINAL:$?;LAST:$global:LASTEXITCODE>"}; function global:prompt { $values=@($?, (& $global:lum_original_prompt)); "WRAPPER:$($values[0]);$($values[1])" }"#;
            let mut command = CommandBuilder::new(&shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut output = Vec::new();
            let mut wait_for = |session: &mut PtySession, expected: &str| {
                output.clear();
                let deadline = Instant::now() + Duration::from_secs(20);
                while Instant::now() < deadline {
                    match session.events.recv_timeout(Duration::from_millis(200)) {
                        Ok(PtyEvent::Output(data)) => output.extend(data),
                        Ok(PtyEvent::Error(error)) => panic!("{error}"),
                        Ok(PtyEvent::Exited) => panic!("시험 셸이 조기에 종료됨"),
                        Err(_) => {}
                    }
                    if String::from_utf8_lossy(&output).contains(expected) {
                        return;
                    }
                }
                panic!(
                    "프롬프트 응답 시간 초과: {}",
                    String::from_utf8_lossy(&output)
                );
            };
            wait_for(&mut session, "WRAPPER:True;ORIGINAL:True;LAST:42>");
            session
                .write(b"Write-Error ('LUM_'+'FAIL') -ErrorAction SilentlyContinue\r")
                .unwrap();
            wait_for(&mut session, "WRAPPER:False;ORIGINAL:False;LAST:42>");
            session.write(b"Write-Output ('LUM_'+'SUCCESS')\r").unwrap();
            wait_for(&mut session, "WRAPPER:True;ORIGINAL:True;LAST:42>");
        }
    }

    #[cfg(windows)]
    #[test]
    fn interactive_history_probe_chains_existing_handler() {
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            let setup = r#"Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; $global:lum_original_seen=0; $global:lum_wrapper_seen=0; Set-PSReadLineOption -AddToHistoryHandler { param($line) $global:lum_original_seen++; return $line -notmatch 'LUM_HIDDEN' }; $global:lum_original_handler=(Get-PSReadLineOption).AddToHistoryHandler; Set-PSReadLineOption -AddToHistoryHandler { param($line) $global:lum_wrapper_seen++; return $global:lum_original_handler.Invoke($line) }; function global:prompt { 'LUM_PROMPT>' }"#;
            let mut command = CommandBuilder::new(&shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut output = Vec::new();
            let mut wait_for = |session: &mut PtySession, expected: &str| {
                output.clear();
                let deadline = Instant::now() + Duration::from_secs(20);
                while Instant::now() < deadline {
                    match session.events.recv_timeout(Duration::from_millis(200)) {
                        Ok(PtyEvent::Output(data)) => output.extend(data),
                        Ok(PtyEvent::Error(error)) => panic!("{error}"),
                        Ok(PtyEvent::Exited) => panic!("시험 셸이 조기에 종료됨"),
                        Err(_) => {}
                    }
                    if String::from_utf8_lossy(&output).contains(expected) {
                        return;
                    }
                }
                panic!(
                    "기록 처리기 응답 시간 초과: {}",
                    String::from_utf8_lossy(&output)
                );
            };
            wait_for(&mut session, "LUM_PROMPT>");
            session.write(b"Write-Output 'LUM_HIDDEN'\r").unwrap();
            wait_for(&mut session, "LUM_PROMPT>");
            session.write(b"Write-Output 'LUM_VISIBLE'\r").unwrap();
            wait_for(&mut session, "LUM_PROMPT>");
            // 문자열을 나눠 입력 에코와 실제 검증 결과를 구분한다.
            session.write(b"$items=[Microsoft.PowerShell.PSConsoleReadLine]::GetHistoryItems(); [Console]::WriteLine(('LUM_'+'RESULT:')+($global:lum_original_seen -ge 3 -and $global:lum_original_seen -eq $global:lum_wrapper_seen)+':'+@($items | Where-Object CommandLine -match 'LUM_HIDDEN').Count+':'+@($items | Where-Object CommandLine -match 'LUM_VISIBLE').Count)\r").unwrap();
            wait_for(&mut session, "LUM_RESULT:True:0:1");
        }
    }

    #[cfg(windows)]
    #[test]
    fn interactive_history_marker_captures_command_output() {
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            // 시험용 셸에서만 신호를 내보낸다. 명령 내용은 신호에 포함하지 않는다.
            let setup = r#"Import-Module PSReadLine; Set-PSReadLineOption -HistorySaveStyle SaveNothing; $global:lum_original_handler=(Get-PSReadLineOption).AddToHistoryHandler; Set-PSReadLineOption -AddToHistoryHandler { param($line) $decision=$global:lum_original_handler.Invoke($line); [Console]::Write(([char]27)+']133;C'+([char]7)); return $decision }; $global:lum_original_prompt={'LUM_PROMPT>'}; function global:prompt { $values=@($?, (& $global:lum_original_prompt)); [Console]::Write(([char]27)+']133;D'+([char]7)); $values[1] }"#;
            let mut command = CommandBuilder::new(&shell);
            command.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", setup]);
            let mut session = PtySession::start_command(command).unwrap();
            let mut tracker = crate::blocks::BlockTracker::default();
            let mut observed = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut sent = false;
            while Instant::now() < deadline {
                match session.events.recv_timeout(Duration::from_millis(200)) {
                    Ok(PtyEvent::Output(data)) => {
                        observed.extend_from_slice(&data);
                        tracker.feed(&data);
                    }
                    Ok(PtyEvent::Error(error)) => panic!("{error}"),
                    Ok(PtyEvent::Exited) => panic!("시험 셸이 조기에 종료됨"),
                    Err(_) => {}
                }
                if !sent && String::from_utf8_lossy(&observed).contains("LUM_PROMPT>") {
                    session
                        .write(b"Write-Output ('LUM_'+'BLOCK_OUTPUT')\r")
                        .unwrap();
                    sent = true;
                }
                if let Some(block) = tracker.completed().back() {
                    assert_eq!(block.command, "");
                    assert!(
                        block.output.contains("LUM_BLOCK_OUTPUT"),
                        "출력이 블록에 없음: {:?}",
                        block.output
                    );
                    assert_eq!(block.exit_code, None);
                    break;
                }
            }
            assert!(
                !tracker.completed().is_empty(),
                "블록 수집 시간 초과: {:?}",
                String::from_utf8_lossy(&observed)
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn existing_powershell_hook_emits_valid_osc() {
        let hook = include_str!("../../../src-tauri/src/commands/powershell_init.ps1");
        let script = format!(
            "{}\n$global:LASTEXITCODE=7; $p=prompt; [Console]::Write('LUM_PROMPT_RETURN:'+$p)",
            hook
        );
        let mut shells = vec![std::ffi::OsString::from("powershell.exe")];
        if let Some(pwsh) = std::env::var_os("LUM_TEST_PWSH") {
            shells.push(pwsh);
        }
        for shell in shells {
            let output = std::process::Command::new(&shell)
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &script,
                ])
                .output()
                .expect("PowerShell 시작 실패");
            assert!(
                output.status.success(),
                "PowerShell 훅 실행 실패: {:?}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output
                    .stdout
                    .windows(b"\x1b]133;D;7\x07".len())
                    .any(|bytes| bytes == b"\x1b]133;D;7\x07")
            );
            assert!(
                output
                    .stdout
                    .windows(b"\x1b]133;A\x07".len())
                    .any(|bytes| bytes == b"\x1b]133;A\x07")
            );
            assert!(
                output
                    .stdout
                    .windows(b"LUM_PROMPT_RETURN:PS ".len())
                    .any(|bytes| bytes == b"LUM_PROMPT_RETURN:PS ")
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn existing_powershell_hook_survives_conpty() {
        let mut command = CommandBuilder::new("powershell.exe");
        command.args(["-NoLogo", "-NoProfile"]);
        let mut session = PtySession::start_command(command).unwrap();
        let hook = include_str!("../../../src-tauri/src/commands/powershell_init.ps1");
        session
            .write(format!("{}\r", hook.trim_end()).as_bytes())
            .unwrap();
        session
            .write(b"$global:LASTEXITCODE=7; Write-Output ('LUM_HOOK_'+'OK')\r")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut output = Vec::new();
        while Instant::now() < deadline {
            match session.events.recv_timeout(Duration::from_millis(200)) {
                Ok(PtyEvent::Output(data)) => output.extend(data),
                Ok(PtyEvent::Error(error)) => panic!("{error}"),
                Ok(PtyEvent::Exited) => panic!("셸이 조기에 종료됨"),
                Err(_) => {}
            }
            if output
                .windows(b"\x1b]133;D;7\x07".len())
                .any(|bytes| bytes == b"\x1b]133;D;7\x07")
                && output
                    .windows(b"\x1b]133;A\x07".len())
                    .any(|bytes| bytes == b"\x1b]133;A\x07")
                && output
                    .windows(b"LUM_HOOK_OK".len())
                    .any(|bytes| bytes == b"LUM_HOOK_OK")
            {
                return;
            }
        }
        panic!(
            "ConPTY에서 기존 훅 신호를 받지 못했습니다: {:?}",
            String::from_utf8_lossy(&output)
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "별도 ConPTY 자식 프로세스에서만 실행하는 시험용 TUI"]
    fn tui_fixture_child() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetStdHandle(kind: u32) -> *mut std::ffi::c_void;
            fn GetConsoleMode(handle: *mut std::ffi::c_void, mode: *mut u32) -> i32;
            fn SetConsoleMode(handle: *mut std::ffi::c_void, mode: u32) -> i32;
        }
        // ConPTY에서 ESC 마우스 입력을 줄 입력 변환 없이 읽는다.
        let handle = unsafe { GetStdHandle((-10i32) as u32) };
        let mut previous = 0;
        assert_ne!(unsafe { GetConsoleMode(handle, &mut previous) }, 0);
        assert_ne!(
            unsafe { SetConsoleMode(handle, (previous & !7) | 0x200) },
            0
        );
        print!(
            "\x1b[2J\x1b[HSHELL_BASE\x1b[?1049h\x1b[2J\x1b[H\x1b[?1003h\x1b[?1006h\x1b[?25lTUI_READY"
        );
        std::io::stdout().flush().unwrap();
        let expected = b"\x1b[<0;4;3M\x1b[<0;4;3m";
        let mut received = vec![0; expected.len()];
        std::io::stdin().read_exact(&mut received).unwrap();
        print!("\x1b[?1003l\x1b[?1006l\x1b[?25h\x1b[?1049l\r\nTUI_DONE");
        std::io::stdout().flush().unwrap();
        unsafe {
            SetConsoleMode(handle, previous);
        }
        assert_eq!(received, expected);
    }

    #[cfg(windows)]
    #[test]
    fn real_tui_receives_mouse_and_restores_primary_screen() {
        let mut command = CommandBuilder::new(std::env::current_exe().unwrap());
        command.args([
            "--ignored",
            "--exact",
            "pty::tests::tui_fixture_child",
            "--nocapture",
        ]);
        let mut session = PtySession::start_command(command).unwrap();
        let pid = session.pid();
        let mut parser = vt100::Parser::new(24, 100, 1000);
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut sent = false;
        let mut output = Vec::new();
        while Instant::now() < deadline {
            match session.events.recv_timeout(Duration::from_millis(200)) {
                Ok(PtyEvent::Output(data)) => {
                    output.extend_from_slice(&data);
                    parser.process(&data);
                }
                Ok(PtyEvent::Error(error)) => panic!("{error}"),
                Ok(PtyEvent::Exited) => break,
                Err(_) => continue,
            }
            if !sent && parser.screen().contents().contains("TUI_READY") {
                assert!(parser.screen().alternate_screen());
                assert!(parser.screen().hide_cursor());
                assert_eq!(
                    parser.screen().mouse_protocol_mode(),
                    vt100::MouseProtocolMode::AnyMotion
                );
                assert_eq!(
                    parser.screen().mouse_protocol_encoding(),
                    vt100::MouseProtocolEncoding::Sgr
                );
                session.resize(80, 20).unwrap();
                parser.set_size(20, 80);
                assert_eq!(session.pid(), pid);
                let mut reporter = crate::mouse::Reporter::default();
                for event in [crate::mouse::Event::Down(0), crate::mouse::Event::Up(0)] {
                    let bytes = reporter
                        .report(
                            vt100::MouseProtocolMode::AnyMotion,
                            vt100::MouseProtocolEncoding::Sgr,
                            event,
                            3,
                            2,
                            0,
                        )
                        .unwrap();
                    session.write(&bytes).unwrap();
                }
                sent = true;
            }
            if sent && String::from_utf8_lossy(&output).contains("1 passed") {
                break;
            }
        }
        let raw = String::from_utf8_lossy(&output);
        assert!(sent, "TUI 준비 시간 초과: {raw}");
        assert!(raw.contains("TUI_DONE"), "TUI 종료 시간 초과: {raw}");
        assert!(raw.contains("1 passed"), "자식 TUI 입력 검증 실패: {raw}");
        assert!(!parser.screen().alternate_screen());
        assert!(!parser.screen().hide_cursor());
        assert_eq!(
            parser.screen().mouse_protocol_mode(),
            vt100::MouseProtocolMode::None
        );
        assert!(parser.screen().contents().contains("SHELL_BASE"));
    }

    #[test]
    fn real_shell_outputs_command_result_and_keeps_pid_after_resize() {
        let mut session = PtySession::start().unwrap();
        let pid = session.pid();
        assert!(pid.is_some());
        session.resize(80, 20).unwrap();
        assert_eq!(session.pid(), pid);
        // 명령 에코와 구분하기 위해 출력 표식을 두 문자열로 나눈다.
        #[cfg(windows)]
        session
            .write(b"Write-Output ('LUM_GPUI_' + 'PTY_OK')\r")
            .unwrap();
        #[cfg(not(windows))]
        session
            .write(b"printf '%s%s\\n' LUM_GPUI_ PTY_OK\r")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut output = Vec::new();
        while Instant::now() < deadline {
            match session.events.recv_timeout(Duration::from_millis(200)) {
                Ok(PtyEvent::Output(data)) => output.extend(data),
                Ok(PtyEvent::Error(error)) => panic!("{error}"),
                Ok(PtyEvent::Exited) => panic!("셸이 조기에 종료됨"),
                Err(_) => {}
            }
            if String::from_utf8_lossy(&output).contains("LUM_GPUI_PTY_OK") {
                return;
            }
        }
        panic!("셸 응답 시간 초과: {}", String::from_utf8_lossy(&output));
    }

    #[test]
    fn shell_osc_markers_reach_command_block_tracker() {
        let mut session = PtySession::start().unwrap();
        #[cfg(windows)]
        session
            .write(b"[Console]::Write(([char]27)+']133;C;check'+([char]7)+'BLOCK_OK'+([char]27)+']133;D;0'+([char]7))\r")
            .unwrap();
        #[cfg(not(windows))]
        session
            .write(b"printf '\\033]133;C;check\\007BLOCK_OK\\033]133;D;0\\007'\r")
            .unwrap();
        let mut tracker = crate::blocks::BlockTracker::default();
        let mut observed = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            match session.events.recv_timeout(Duration::from_millis(200)) {
                Ok(PtyEvent::Output(data)) => {
                    observed.extend_from_slice(&data);
                    tracker.feed(&data);
                }
                Ok(PtyEvent::Error(error)) => panic!("{error}"),
                Ok(PtyEvent::Exited) => panic!("셸이 조기에 종료됨"),
                Err(_) => {}
            }
            if let Some(block) = tracker.completed().front() {
                assert_eq!(block.command, "check");
                assert_eq!(block.output, "BLOCK_OK");
                assert_eq!(block.exit_code, Some(0));
                return;
            }
        }
        panic!(
            "셸의 OSC 133 신호를 받지 못했습니다: {:?}",
            String::from_utf8_lossy(&observed)
        );
    }
}
