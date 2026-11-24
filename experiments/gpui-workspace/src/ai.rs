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
    #[cfg(feature = "embedded-ai")]
    Progress(String),
    Finished,
    Error(String),
}

pub struct AiRequest {
    pub events: Receiver<AiEvent>,
    cancelled: Arc<AtomicBool>,
}

#[cfg(feature = "embedded-ai")]
async fn wait_for_embedded_turn<'a>(
    gate: &'a tokio::sync::Mutex<()>,
    cancelled: &AtomicBool,
) -> Option<tokio::sync::MutexGuard<'a, ()>> {
    let lock = gate.lock();
    tokio::pin!(lock);
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return None;
        }
        tokio::select! {
            guard = &mut lock => {
                return if cancelled.load(Ordering::Relaxed) { None } else { Some(guard) };
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
    }
}

impl AiRequest {
    #[cfg(test)]
    pub fn pending_for_test() -> (Self, Arc<AtomicBool>, std::sync::mpsc::SyncSender<AiEvent>) {
        let (sender, events) = sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        (
            Self {
                events,
                cancelled: cancelled.clone(),
            },
            cancelled,
            sender,
        )
    }

    #[cfg(test)]
    pub fn disconnected_for_test() -> Self {
        let (sender, events) = sync_channel(1);
        drop(sender);
        Self {
            events,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    #[cfg(test)]
    pub fn error_for_test(message: &str) -> Self {
        let (sender, events) = sync_channel(1);
        sender.send(AiEvent::Error(message.into())).unwrap();
        Self {
            events,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    #[cfg(test)]
    pub fn finished_for_test() -> Self {
        let (sender, events) = sync_channel(1);
        sender.send(AiEvent::Finished).unwrap();
        Self {
            events,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    #[cfg(feature = "embedded-ai")]
    pub fn start_embedded(prompt: String) -> Self {
        Self::start_embedded_with_selection(prompt, None)
    }

    #[cfg(feature = "embedded-ai")]
    pub fn start_embedded_with_selection(
        prompt: String,
        selected: Option<lum_model_key::ModelKey>,
    ) -> Self {
        let path = dirs::home_dir()
            .unwrap_or_else(|| ".".into())
            .join(".lum_config.json");
        Self::start_embedded_with_config_and_selection(prompt, path, selected)
    }

    #[cfg(feature = "embedded-ai")]
    fn start_embedded_with_config(prompt: String, path: std::path::PathBuf) -> Self {
        Self::start_embedded_with_config_and_selection(prompt, path, None)
    }

    #[cfg(feature = "embedded-ai")]
    fn start_embedded_with_config_and_selection(
        prompt: String,
        path: std::path::PathBuf,
        selected: Option<lum_model_key::ModelKey>,
    ) -> Self {
        let (tx, events) = sync_channel(128);
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                let key = match selected {
                    Some(key) => key,
                    None => crate::model_config::saved_model(&path)
                        .map_err(anyhow::Error::msg)?
                        .ok_or_else(|| {
                            anyhow::anyhow!(
                                "저장된 내장 모델이 없습니다. 기존 LUM에서 모델을 먼저 설정하세요"
                            )
                        })?,
                };
                crate::model_config::validate_model_files(&key).map_err(anyhow::Error::msg)?;
                static RUNTIME: std::sync::OnceLock<Result<tokio::runtime::Runtime, String>> =
                    std::sync::OnceLock::new();
                let runtime = RUNTIME
                    .get_or_init(|| {
                        tokio::runtime::Builder::new_multi_thread()
                            .enable_all()
                            .build()
                            .map_err(|error| error.to_string())
                    })
                    .as_ref()
                    .map_err(|error| anyhow::anyhow!("내장 런타임 시작 실패: {error}"))?;
                runtime.block_on(async {
                    static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
                    let _ = tx.send(AiEvent::Progress("내장 모델 사용 순서 대기 중".into()));
                    let Some(_turn) = wait_for_embedded_turn(&GATE, &signal).await else {
                        return Ok(());
                    };
                    let progress = |message| {
                        let _ = tx.send(AiEvent::Progress(message));
                    };
                    match key {
                        lum_model_key::ModelKey::Gguf {
                            model_dir,
                            gguf_file,
                        } => {
                            lum_inference::load_model(&model_dir, &gguf_file, progress)
                                .await
                                .map_err(anyhow::Error::msg)?;
                        }
                        lum_model_key::ModelKey::Lora {
                            model_dir,
                            gguf_file,
                            lora_adapter,
                        } => {
                            lum_inference::load_model_with_lora(
                                &model_dir,
                                &gguf_file,
                                &lora_adapter,
                                progress,
                            )
                            .await
                            .map_err(anyhow::Error::msg)?;
                        }
                        lum_model_key::ModelKey::Isq {
                            model_path,
                            isq_type,
                        } => {
                            let isq = lum_inference::parse_isq_setting(&isq_type)
                                .map_err(anyhow::Error::msg)?;
                            lum_inference::load_model_normal(&model_path, isq, progress)
                                .await
                                .map_err(anyhow::Error::msg)?;
                        }
                    }
                    if signal.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let _ = tx.send(AiEvent::Progress("내장 모델 추론 중".into()));
                    lum_inference::infer_stream(&prompt, &signal, false, |token| {
                        let _ = tx.send(AiEvent::Token(token));
                    })
                    .await
                    .map_err(anyhow::Error::msg)?;
                    Ok(())
                })
            })();
            if !signal.load(Ordering::Relaxed) {
                let _ = tx.send(match result {
                    Ok(()) => AiEvent::Finished,
                    Err(error) => AiEvent::Error(format!("내장 모델 오류: {error:#}")),
                });
            }
        });
        Self { events, cancelled }
    }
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

#[cfg(feature = "embedded-ai")]
fn smoke_embedded_request(prompt: String) -> Result<AiRequest> {
    Ok(match std::env::var_os("LUM_GPUI_SMOKE_MODEL") {
        Some(path) => {
            let key = lum_model_key::ModelKey::parse(&path.to_string_lossy())
                .ok_or_else(|| anyhow::anyhow!("시험용 모델 경로가 올바르지 않습니다"))?;
            AiRequest::start_embedded_with_selection(prompt, Some(key))
        }
        None => match std::env::var_os("LUM_GPUI_SMOKE_CONFIG") {
            Some(path) => AiRequest::start_embedded_with_config(prompt, path.into()),
            None => AiRequest::start_embedded(prompt),
        },
    })
}

#[cfg(feature = "embedded-ai")]
pub fn smoke_test_embedded() -> Result<()> {
    use std::time::Instant;
    let request = smoke_embedded_request("한 단어로 인사해 주세요.".into())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut received = 0usize;
    while Instant::now() < deadline {
        match request.events.recv_timeout(Duration::from_secs(1)) {
            Ok(AiEvent::Token(token)) => received += token.len(),
            Ok(AiEvent::Progress(_)) => eprintln!("내장 모델 로드 또는 추론 진행 중"),
            Ok(AiEvent::Finished) if received > 0 => return Ok(()),
            Ok(AiEvent::Finished) => bail!("내장 모델의 응답이 비어 있습니다"),
            Ok(AiEvent::Error(error)) => bail!("{error}"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                bail!("내장 모델 작업이 예기치 않게 종료됐습니다")
            }
        }
    }
    bail!("내장 모델 검증 시간이 초과됐습니다")
}

#[cfg(feature = "embedded-ai")]
pub fn smoke_test_embedded_cancel() -> Result<()> {
    use std::time::Instant;
    let request = smoke_embedded_request("숫자 1부터 1000까지 차례대로 적어 주세요.".into())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if Instant::now() >= deadline {
            bail!("중단 시험의 첫 응답을 기다리는 시간이 초과됐습니다");
        }
        match request.events.recv_timeout(Duration::from_secs(1)) {
            Ok(AiEvent::Token(token)) if !token.is_empty() => break,
            Ok(AiEvent::Token(_) | AiEvent::Progress(_)) => {}
            Ok(AiEvent::Finished) => bail!("중단 전에 추론이 완료됐습니다"),
            Ok(AiEvent::Error(error)) => bail!("{error}"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                bail!("추론 작업이 예기치 않게 종료됐습니다")
            }
        }
    }
    request.cancelled.store(true, Ordering::Relaxed);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if Instant::now() >= deadline {
            bail!("중단 후 추론 작업이 종료되지 않았습니다");
        }
        match request.events.recv_timeout(Duration::from_millis(100)) {
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            | Ok(AiEvent::Token(_) | AiEvent::Progress(_)) => {}
            Ok(AiEvent::Finished | AiEvent::Error(_)) => {
                bail!("중단 후 완료 또는 오류 이벤트가 전달됐습니다")
            }
        }
    }
    smoke_test_embedded()
}

fn api_url(base: &str, endpoint: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(&format!("{}/{endpoint}", base.trim_end_matches('/')))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("인증 정보나 쿼리가 없는 HTTP(S) 서버 주소를 입력하세요");
    }
    Ok(url)
}

pub fn list_server_models(base: &str) -> Result<Vec<String>> {
    let url = api_url(base, "models")?;
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut request = client.get(url);
    if let Ok(key) = std::env::var("LUM_GPUI_AI_KEY") {
        if !key.is_empty() {
            request = request.bearer_auth(key);
        }
    }
    let response = request
        .send()
        .context("모델 목록 서버 연결 실패")?
        .error_for_status()?;
    let mut data = Vec::new();
    response.take(1024 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 1024 * 1024 {
        bail!("모델 목록 응답이 너무 큽니다");
    }
    let value: Value = serde_json::from_slice(&data).context("모델 목록 형식 오류")?;
    let entries = value
        .get("data")
        .and_then(Value::as_array)
        .context("모델 목록에 data 배열이 없습니다")?;
    let mut models = Vec::new();
    for entry in entries {
        if let Some(id) = entry.get("id").and_then(Value::as_str) {
            if !id.trim().is_empty()
                && id.len() <= 512
                && !id.chars().any(char::is_control)
                && !models.iter().any(|existing| existing == id)
            {
                models.push(id.to_string());
                if models.len() == 20 {
                    break;
                }
            }
        }
    }
    Ok(models)
}

fn stream(
    base: &str,
    model: &str,
    prompt: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(String) -> bool,
) -> Result<()> {
    let url = api_url(base, "chat/completions")?;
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

    #[cfg(feature = "embedded-ai")]
    #[test]
    fn embedded_turn_wait_is_cancellable_and_releases_for_next_request() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let gate = tokio::sync::Mutex::new(());
            let first = gate.lock().await;
            let cancelled = Arc::new(AtomicBool::new(false));
            let signal = cancelled.clone();
            let sender = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                signal.store(true, Ordering::Relaxed);
            });
            let result = tokio::time::timeout(
                Duration::from_secs(2),
                wait_for_embedded_turn(&gate, &cancelled),
            )
            .await
            .expect("대기 중단 시간 초과");
            assert!(result.is_none());
            sender.join().unwrap();
            drop(first);
            assert!(wait_for_embedded_turn(&gate, &cancelled).await.is_none());
            let next = AtomicBool::new(false);
            assert!(wait_for_embedded_turn(&gate, &next).await.is_some());
        });
    }

    #[cfg(feature = "embedded-ai")]
    #[test]
    fn missing_embedded_model_returns_error_event() {
        let root = std::env::temp_dir().join(format!("lum-ai-missing-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("config.json");
        let request = AiRequest::start_embedded_with_config("질문".into(), path.clone());
        assert!(
            matches!(request.events.recv_timeout(Duration::from_secs(5)), Ok(AiEvent::Error(message)) if message.contains("저장된 내장 모델이 없습니다"))
        );
        let selected = lum_model_key::ModelKey::Gguf {
            model_dir: root.to_string_lossy().into_owned(),
            gguf_file: "selected.gguf".into(),
        };
        let request = AiRequest::start_embedded_with_config_and_selection(
            "질문".into(),
            path.clone(),
            Some(selected),
        );
        assert!(
            matches!(request.events.recv_timeout(Duration::from_secs(5)), Ok(AiEvent::Error(message)) if message.contains("GGUF 모델 파일을 찾을 수 없습니다"))
        );
        assert!(!path.exists());
        let missing = root.join("missing.gguf");
        std::fs::write(
            &path,
            serde_json::json!({"mistral_last_embed_key": missing.to_string_lossy()}).to_string(),
        )
        .unwrap();
        let request = AiRequest::start_embedded_with_config("질문".into(), path.clone());
        assert!(
            matches!(request.events.recv_timeout(Duration::from_secs(5)), Ok(AiEvent::Error(message)) if message.contains("GGUF 모델 파일을 찾을 수 없습니다"))
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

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
    fn lists_server_models_without_silently_choosing_one() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET /v1/models "));
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
            }
            let body = r#"{"data":[{"id":"model-a"},{"id":"model-b"},{"id":"model-a"},{"id":"bad\nname"}]}"#;
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        assert_eq!(
            list_server_models(&format!("http://{address}/v1")).unwrap(),
            ["model-a", "model-b"]
        );
        worker.join().unwrap();
        assert!(api_url("http://user:password@localhost/v1", "models").is_err());
        assert!(api_url("http://localhost/v1?key=secret", "models").is_err());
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
