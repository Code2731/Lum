//! 외부 프로세스 출력 상한 헬퍼.
//!
//! `Command::output()`은 자식 프로세스의 stdout/stderr를 무제한으로 메모리에 적재한다.
//! git diff 등 대용량 출력을 내는 로컬 명령을 상한 내에서만 보관하고, 초과분은 계속
//! 읽어 버려 자식이 파이프 블록으로 멈추지 않게 한다.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;
use tokio::io::AsyncReadExt;

/// 상한 내에서 수집한 프로세스 실행 결과.
#[derive(Debug)]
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

async fn read_capped_stream<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    cap: usize,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut out = Vec::with_capacity(cap.min(64 * 1024));
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = reader.read(&mut chunk).await?;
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

/// 동기 자식 프로세스를 `timeout` 내에 종료할 때까지 기다린다.
/// stdout/stdin/stderr는 null로 닫고, 초과 시 kill 후 `TimedOut`을 반환한다.
pub fn status_with_timeout(
    command: &mut Command,
    timeout: Duration,
) -> std::io::Result<ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn()?;
    let started = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "프로세스 실행 시간 초과",
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// 비동기 자식 프로세스를 실행하고 stdout/stderr를 각각 상한까지만 보관한다.
/// `timeout`이 주어지면 초과 시 프로세스를 종료하고 `TimedOut` 오류를 반환한다.
pub async fn output_capped_tokio(
    command: &mut tokio::process::Command,
    stdout_cap: usize,
    stderr_cap: usize,
    timeout: Option<Duration>,
) -> std::io::Result<CappedOutput> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_task = tokio::spawn(async move {
        match stdout {
            Some(stream) => read_capped_stream(stream, stdout_cap).await,
            None => Ok((Vec::new(), false)),
        }
    });
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(stream) => read_capped_stream(stream, stderr_cap).await,
            None => Ok((Vec::new(), false)),
        }
    });

    let wait_result = match timeout {
        Some(duration) => match tokio::time::timeout(duration, child.wait()).await {
            Ok(result) => result,
            Err(_) => {
                let _ = child.start_kill();
                let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
                stdout_task.abort();
                stderr_task.abort();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "명령 실행 시간 초과",
                ));
            }
        },
        None => child.wait().await,
    };
    let status = wait_result?;
    let (stdout, stdout_truncated) = stdout_task
        .await
        .map_err(|_| std::io::Error::other("stdout reader task panicked"))??;
    let (stderr, stderr_truncated) = stderr_task
        .await
        .map_err(|_| std::io::Error::other("stderr reader task panicked"))??;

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

    #[cfg(windows)]
    fn noisy_tokio_command() -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args([
            "/C",
            "(for /L %i in (1,1,5000) do @echo 0123456789) & (for /L %i in (1,1,5000) do @echo abcdefghij 1>&2)",
        ]);
        cmd
    }

    #[cfg(not(windows))]
    fn noisy_tokio_command() -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args([
            "-c",
            "i=0; while [ $i -lt 5000 ]; do echo 0123456789; echo abcdefghij >&2; i=$((i+1)); done",
        ]);
        cmd
    }

    #[cfg(windows)]
    fn slow_tokio_command() -> tokio::process::Command {
        // 셸 래퍼 없이 직접 실행해 타임아웃 kill 시 자식 프로세스가 남지 않게 한다.
        let mut cmd = tokio::process::Command::new("ping");
        cmd.args(["-n", "10", "127.0.0.1"]);
        cmd
    }

    #[cfg(not(windows))]
    fn slow_tokio_command() -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new("sleep");
        cmd.arg("5");
        cmd
    }

    #[cfg(windows)]
    fn fast_std_command() -> Command {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "exit 0"]);
        cmd
    }

    #[cfg(not(windows))]
    fn fast_std_command() -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "exit 0"]);
        cmd
    }

    #[cfg(windows)]
    fn slow_std_command() -> Command {
        let mut cmd = Command::new("ping");
        cmd.args(["-n", "10", "127.0.0.1"]);
        cmd
    }

    #[cfg(not(windows))]
    fn slow_std_command() -> Command {
        let mut cmd = Command::new("sleep");
        cmd.arg("5");
        cmd
    }

    #[test]
    fn status_with_timeout_는_느린_명령을_종료하고_빠른_명령은_통과시킨다() {
        let mut fast = fast_std_command();
        assert!(status_with_timeout(&mut fast, Duration::from_secs(5))
            .unwrap()
            .success());

        let mut slow = slow_std_command();
        let started = std::time::Instant::now();
        let err = status_with_timeout(&mut slow, Duration::from_millis(100)).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn output_capped_tokio_는_상한과_양쪽_파이프를_처리한다() {
        let mut cmd = noisy_tokio_command();
        let out = output_capped_tokio(&mut cmd, 128, 64, Some(Duration::from_secs(10)))
            .await
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 128);
        assert_eq!(out.stderr.len(), 64);
        assert!(out.stdout_truncated);
        assert!(out.stderr_truncated);
    }

    #[tokio::test]
    async fn output_capped_tokio_는_타임아웃시_프로세스를_종료한다() {
        let mut cmd = slow_tokio_command();
        let started = std::time::Instant::now();
        let err = output_capped_tokio(&mut cmd, 1024, 1024, Some(Duration::from_millis(100)))
            .await
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
