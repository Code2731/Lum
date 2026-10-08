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
}

impl PtySession {
    pub fn start() -> Result<Self> {
        let pair = native_pty_system().openpty(size(100, 24))?;
        #[cfg(windows)]
        let command = CommandBuilder::new("powershell.exe");
        #[cfg(not(windows))]
        let command =
            CommandBuilder::new(std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()));
        let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let mut reader = pair.master.try_clone_reader()?;
        let child = pair
            .slave
            .spawn_command(command)
            .context("셸을 시작하지 못했습니다")?;
        drop(pair.slave);
        let (tx, events) = sync_channel(128);
        let response_writer = writer.clone();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            let mut query = Vec::new();
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => {
                        let _ = tx.send(PtyEvent::Exited);
                        break;
                    }
                    Ok(count) => {
                        // ConPTY의 초기 커서 질의에 응답해야 첫 resize가 멈추지 않는다.
                        for byte in &buffer[..count] {
                            query.push(*byte);
                            if query.len() > 4 {
                                query.remove(0);
                            }
                            if query == b"\x1b[6n" {
                                if let Ok(mut writer) = response_writer.lock() {
                                    let _ = writer.write_all(b"\x1b[1;1R");
                                    let _ = writer.flush();
                                }
                                query.clear();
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
        })
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| anyhow::anyhow!("PTY 입력 잠금 오류"))?;
        writer.write_all(data)?;
        writer.flush()?;
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.resize(size(cols, rows))?;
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
}
