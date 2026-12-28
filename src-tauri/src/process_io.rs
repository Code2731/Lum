//! 외부 프로세스 출력 상한 헬퍼.
//!
//! `Command::output()`은 자식 프로세스의 stdout/stderr를 무제한으로 메모리에 적재한다.
//! git diff 등 대용량 출력을 내는 로컬 명령을 상한 내에서만 보관하고, 초과분은 계속
//! 읽어 버려 자식이 파이프 블록으로 멈추지 않게 한다.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};

/// 상한 내에서 수집한 프로세스 실행 결과.
pub struct CappedOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

fn read_capped_drain<R: Read>(mut reader: R, cap: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut out = Vec::with_capacity(cap.min(64 * 1024));
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        let remaining = cap.saturating_sub(out.len());
        if remaining > 0 {
            let keep = remaining.min(n);
            out.extend_from_slice(&chunk[..keep]);
            if keep < n {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }
    Ok((out, truncated))
}

/// `Command`를 실행하고 stdout/stderr를 각각의 상한까지만 보관한다.
/// 두 스트림을 별도 스레드로 동시에 읽어 파이프 교착을 막는다.
pub fn output_capped(
    command: &mut Command,
    stdout_cap: usize,
    stderr_cap: usize,
) -> std::io::Result<CappedOutput> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (status, (stdout, stdout_truncated), (stderr, stderr_truncated)) =
        std::thread::scope(|scope| -> std::io::Result<_> {
            let stdout_handle =
                stdout.map(|stream| scope.spawn(move || read_capped_drain(stream, stdout_cap)));
            let stderr_handle =
                stderr.map(|stream| scope.spawn(move || read_capped_drain(stream, stderr_cap)));

            let status = child.wait()?;
            let stdout_pair = match stdout_handle {
                Some(handle) => handle
                    .join()
                    .map_err(|_| std::io::Error::other("stdout reader thread panicked"))??,
                None => (Vec::new(), false),
            };
            let stderr_pair = match stderr_handle {
                Some(handle) => handle
                    .join()
                    .map_err(|_| std::io::Error::other("stderr reader thread panicked"))??,
                None => (Vec::new(), false),
            };
            Ok((status, stdout_pair, stderr_pair))
        })?;

    Ok(CappedOutput {
        status,
        stdout,
        stderr,
        stdout_truncated,
        stderr_truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_capped_drain_는_초과분을_버리되_끝까지_읽는다() {
        let input = vec![b'a'; 200_000];
        let (out, truncated) = read_capped_drain(&input[..], 1024).unwrap();
        assert_eq!(out.len(), 1024);
        assert!(truncated);

        let (out, truncated) = read_capped_drain(&b"hello"[..], 5).unwrap();
        assert_eq!(out, b"hello");
        assert!(!truncated);
    }

    #[cfg(windows)]
    fn noisy_command() -> Command {
        let mut cmd = Command::new("cmd");
        cmd.args([
            "/C",
            "(for /L %i in (1,1,5000) do @echo 0123456789) & (for /L %i in (1,1,5000) do @echo abcdefghij 1>&2)",
        ]);
        cmd
    }

    #[cfg(not(windows))]
    fn noisy_command() -> Command {
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            "i=0; while [ $i -lt 5000 ]; do echo 0123456789; echo abcdefghij >&2; i=$((i+1)); done",
        ]);
        cmd
    }

    #[test]
    fn output_capped_는_양쪽_파이프를_동시에_비우며_상한을_지킨다() {
        let mut cmd = noisy_command();
        let out = output_capped(&mut cmd, 128, 64).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 128);
        assert_eq!(out.stderr.len(), 64);
        assert!(out.stdout_truncated);
        assert!(out.stderr_truncated);
    }
}
