use anyhow::{Context, Result, bail};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, sync_channel},
};
use std::time::Duration;

pub enum AiEvent {
    Token(String),
    Finished,
    Error(String),
}

pub struct AiRequest {
    pub events: Receiver<AiEvent>,
    cancelled: Arc<AtomicBool>,
}

impl AiRequest {
    pub fn start(base: String, model: String, prompt: String) -> Self {
        let (tx, events) = sync_channel(128);
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        std::thread::spawn(move || {
            let result = stream(&base, &model, &prompt, &signal, |token| {
                tx.send(AiEvent::Token(token)).is_ok()
            });
            if !signal.load(Ordering::Relaxed) {
                let event = match result {
                    Ok(()) => AiEvent::Finished,
                    Err(error) => AiEvent::Error(format!("{error:#}")),
                };
                let _ = tx.send(event);
            }
        });
        Self { events, cancelled }
    }
}

impl Drop for AiRequest {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

fn stream(
    base: &str,
    model: &str,
    prompt: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(String) -> bool,
) -> Result<()> {
    let url = reqwest::Url::parse(&format!("{}/chat/completions", base.trim_end_matches('/')))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!("HTTP(S) 서버 주소를 입력하세요");
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut request = client.post(url).json(&json!({
        "model": model, "stream": true,
        "messages": [{"role": "user", "content": prompt}],
    }));
    if let Ok(key) = std::env::var("LUM_GPUI_AI_KEY") {
        if !key.is_empty() {
            request = request.bearer_auth(key);
        }
    }
    let response = request
        .send()
        .context("AI 서버 연결 실패")?
        .error_for_status()?;
    // 서버 응답 전체를 제한해 잘못된 엔드포인트가 무한히 메모리를 쓰지 못하게 한다.
    let reader = BufReader::new(response.take(4 * 1024 * 1024));
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        match parse_data(&line?)? {
            Some(StreamData::Done) => return Ok(()),
            Some(StreamData::Token(token)) => {
                if !emit(token) {
                    return Ok(());
                }
            }
            None => {}
        }
    }
    bail!("AI 스트림이 완료 표시 없이 종료됐습니다");
}

enum StreamData {
    Token(String),
    Done,
}

fn parse_data(line: &str) -> Result<Option<StreamData>> {
    let Some(data) = line.strip_prefix("data:") else {
        return Ok(None);
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Ok(Some(StreamData::Done));
    }
    if data.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(data).context("AI 스트림 JSON 형식 오류")?;
    if let Some(error) = value.get("error") {
        bail!("AI 서버 오류: {error}");
    }
    Ok(value
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .map(|content| StreamData::Token(content.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_content_and_done_without_treating_metadata_as_text() {
        assert!(matches!(
            parse_data("data: [DONE]").unwrap(),
            Some(StreamData::Done)
        ));
        assert!(
            matches!(parse_data("data: {\"choices\":[{\"delta\":{\"content\":\"한글\"}}]}").unwrap(), Some(StreamData::Token(text)) if text == "한글")
        );
        assert!(
            parse_data("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}")
                .unwrap()
                .is_none()
        );
        assert!(parse_data(": keepalive").unwrap().is_none());
    }

    #[test]
    fn propagates_server_and_format_errors() {
        assert!(parse_data("data: {\"error\":\"model not found\"}").is_err());
        assert!(parse_data("data: broken").is_err());
    }

    fn mock_server(body: &'static str) -> (String, std::thread::JoinHandle<()>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request = vec![0; length];
            reader.read_exact(&mut request).unwrap();
            let request: Value = serde_json::from_slice(&request).unwrap();
            assert_eq!(request["stream"], true);
            assert_eq!(request["model"], "test-model");
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        (format!("http://{address}/v1"), worker)
    }

    #[test]
    fn streams_from_http_server_and_reports_truncated_response() {
        let (base, worker) = mock_server(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\ndata: [DONE]\n\n",
        );
        let mut text = String::new();
        stream(
            &base,
            "test-model",
            "question",
            &AtomicBool::new(false),
            |token| {
                text.push_str(&token);
                true
            },
        )
        .unwrap();
        worker.join().unwrap();
        assert_eq!(text, "hello");
        let (base, worker) = mock_server("data: {\"choices\":[]}\n\n");
        assert!(
            stream(
                &base,
                "test-model",
                "question",
                &AtomicBool::new(false),
                |_| true
            )
            .is_err()
        );
        worker.join().unwrap();
    }
}
