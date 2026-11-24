//! UI와 분리된 mistral.rs 모델 로딩 및 추론.

use futures_util::FutureExt;
use mistralrs::{
    GgufLoraModelBuilder, GgufModelBuilder, IsqSetting, Model, ResponseOk, TextMessageRole,
    TextMessages, TextModelBuilder,
};
use mistralrs_core::Ordering as LoraOrdering;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use tokio::sync::Mutex;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("");
    if let Some(rest) = text.split("Unknown GGUF architecture `").nth(1) {
        if let Some(name) = rest.split('`').next() {
            if !name.is_empty()
                && name.len() <= 64
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return format!(
                    "현재 mistral.rs 버전은 GGUF 모델 구조 '{name}'을 지원하지 않습니다"
                );
            }
        }
    }
    "내장 모델 처리 중 예기치 않은 오류가 발생했습니다. 모델과 엔진 버전을 확인하세요".into()
}

async fn catch_load<F, T, E>(future: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    match std::panic::AssertUnwindSafe(future).catch_unwind().await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(error.to_string()),
        Err(payload) => Err(panic_message(payload.as_ref())),
    }
}

pub fn parse_isq_setting(value: &str) -> Result<IsqSetting, String> {
    use mistralrs::{IsqBits, IsqType};
    match value {
        "Auto2" => Ok(IsqSetting::Auto(IsqBits::Two)),
        "Auto3" => Ok(IsqSetting::Auto(IsqBits::Three)),
        "Auto4" => Ok(IsqSetting::Auto(IsqBits::Four)),
        "Auto5" => Ok(IsqSetting::Auto(IsqBits::Five)),
        "Auto6" => Ok(IsqSetting::Auto(IsqBits::Six)),
        "Auto8" => Ok(IsqSetting::Auto(IsqBits::Eight)),
        "Q2K" => Ok(IsqSetting::Specific(IsqType::Q2K)),
        "Q3K" => Ok(IsqSetting::Specific(IsqType::Q3K)),
        "Q4_0" => Ok(IsqSetting::Specific(IsqType::Q4_0)),
        "Q4K" | "Q4_K_M" => Ok(IsqSetting::Specific(IsqType::Q4K)),
        "Q5_0" => Ok(IsqSetting::Specific(IsqType::Q5_0)),
        "Q5K" | "Q5_K_M" => Ok(IsqSetting::Specific(IsqType::Q5K)),
        "Q6K" | "Q6_K" => Ok(IsqSetting::Specific(IsqType::Q6K)),
        "Q8_0" => Ok(IsqSetting::Specific(IsqType::Q8_0)),
        "Q8K" => Ok(IsqSetting::Specific(IsqType::Q8K)),
        "HQQ4" => Ok(IsqSetting::Specific(IsqType::HQQ4)),
        "HQQ8" => Ok(IsqSetting::Specific(IsqType::HQQ8)),
        other => Err(format!("알 수 없는 ISQ 타입: {other}")),
    }
}

fn isq_key(isq: &IsqSetting) -> String {
    use mistralrs::IsqBits;
    match isq {
        IsqSetting::Auto(bits) => format!(
            "Auto{}",
            match bits {
                IsqBits::Two => 2,
                IsqBits::Three => 3,
                IsqBits::Four => 4,
                IsqBits::Five => 5,
                IsqBits::Six => 6,
                IsqBits::Eight => 8,
            }
        ),
        IsqSetting::Specific(ty) => format!("{ty:?}"),
    }
}

struct LoadedState {
    model: Arc<Model>,
    key: String,
}
static ENGINE: OnceLock<Mutex<Option<LoadedState>>> = OnceLock::new();
static LAST_LOAD_ERROR: OnceLock<StdMutex<Option<String>>> = OnceLock::new();

fn engine_mutex() -> &'static Mutex<Option<LoadedState>> {
    ENGINE.get_or_init(|| Mutex::new(None))
}
fn load_error_mutex() -> &'static StdMutex<Option<String>> {
    LAST_LOAD_ERROR.get_or_init(|| StdMutex::new(None))
}
fn clear_load_error() {
    if let Ok(mut guard) = load_error_mutex().lock() {
        *guard = None;
    }
}
fn record_load_error(message: String) {
    if let Ok(mut guard) = load_error_mutex().lock() {
        *guard = Some(message);
    }
}
pub fn last_load_error() -> Option<String> {
    load_error_mutex()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}
pub fn loaded_key() -> Option<String> {
    engine_mutex()
        .try_lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|state| state.key.clone()))
}
pub fn engine_busy() -> bool {
    engine_mutex().try_lock().is_err()
}
pub async fn unload_model() {
    *engine_mutex().lock().await = None;
    clear_load_error();
}

pub async fn load_model(
    model_dir: &str,
    gguf_filename: &str,
    mut progress: impl FnMut(String) + Send,
) -> Result<String, String> {
    let key = format!("{model_dir}/{gguf_filename}");
    let mut guard = engine_mutex().lock().await;
    if guard.as_ref().is_some_and(|state| state.key == key) {
        return Ok(format!("이미 로드됨: {gguf_filename}"));
    }
    *guard = None;
    clear_load_error();
    progress(format!("🔄 {gguf_filename} GGUF 파싱 + 레이어 로드 중..."));
    let model = catch_load(
        GgufModelBuilder::new(model_dir.to_string(), vec![gguf_filename.to_string()]).build(),
    )
    .await
    .map_err(|error| {
        let message = format!("mistralrs GGUF 로드 실패 ({key}): {error}");
        record_load_error(message.clone());
        progress(format!("❌ 로드 실패: {error}"));
        message
    })?;
    *guard = Some(LoadedState {
        model: Arc::new(model),
        key,
    });
    clear_load_error();
    progress(format!("✅ {gguf_filename} 로드 완료"));
    Ok(format!("로드 완료: {gguf_filename}"))
}

async fn current_model() -> Result<Arc<Model>, String> {
    engine_mutex()
        .lock()
        .await
        .as_ref()
        .map(|state| state.model.clone())
        .ok_or_else(|| "엔진 미로드 — 먼저 로드 필요".to_string())
}

async fn wait_for_cancel(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn until_cancelled<F: std::future::Future>(
    cancel: &AtomicBool,
    future: F,
) -> Option<F::Output> {
    tokio::select! {
        biased;
        _ = wait_for_cancel(cancel) => None,
        result = future => Some(result),
    }
}

pub async fn infer_once(prompt: &str) -> Result<String, String> {
    let model = current_model().await?;
    let messages = TextMessages::new().add_message(TextMessageRole::User, prompt);
    let response = model
        .send_chat_request(messages)
        .await
        .map_err(|error| format!("추론 실패: {error}"))?;
    Ok(response
        .choices
        .first()
        .and_then(|choice| choice.message.content.clone())
        .unwrap_or_default())
}

pub async fn infer_stream(
    prompt: &str,
    cancel: &Arc<AtomicBool>,
    show_reasoning: bool,
    mut emit: impl FnMut(String) + Send,
) -> Result<String, String> {
    let model = current_model().await?;
    let messages = TextMessages::new().add_message(TextMessageRole::User, prompt);
    let Some(result) = until_cancelled(cancel, model.stream_chat_request(messages)).await else {
        return Ok(String::new());
    };
    let mut stream = result.map_err(|error| format!("스트림 시작 실패: {error}"))?;
    let mut full = String::new();
    loop {
        let Some(Some(response)) = until_cancelled(cancel, stream.next()).await else {
            break;
        };
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match response.as_result() {
            Ok(ResponseOk::Chunk(chunk)) => {
                let Some(choice) = chunk.choices.first() else {
                    continue;
                };
                if let Some(content) = &choice.delta.content {
                    if !content.is_empty() {
                        full.push_str(content);
                        emit(content.clone());
                    }
                }
                if show_reasoning {
                    if let Some(reasoning) = &choice.delta.reasoning_content {
                        if !reasoning.is_empty() {
                            full.push_str(reasoning);
                            emit(reasoning.clone());
                        }
                    }
                }
                if choice.finish_reason.is_some() {
                    break;
                }
            }
            Ok(ResponseOk::Done(_)) => break,
            Ok(_) => {}
            Err(error) => return Err(format!("스트림 에러: {error}")),
        }
    }
    Ok(full)
}

fn resolve_lora_ordering(adapter: &str, filename: &str) -> Result<LoraOrdering, String> {
    let path = std::path::Path::new(adapter).join("ordering.json");
    match std::fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content)
            .map_err(|error| format!("ordering.json 파싱 실패: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(LoraOrdering {
            adapters: None,
            layers: None,
            base_model_id: filename.to_string(),
            preload_adapters: None,
        }),
        Err(error) => Err(format!("ordering.json 읽기 실패: {error}")),
    }
}

pub async fn load_model_with_lora(
    model_dir: &str,
    filename: &str,
    adapter: &str,
    mut progress: impl FnMut(String) + Send,
) -> Result<String, String> {
    let key = format!("{model_dir}/{filename}+lora:{adapter}");
    let mut guard = engine_mutex().lock().await;
    if guard.as_ref().is_some_and(|state| state.key == key) {
        return Ok(format!("이미 로드됨: {filename} + LoRA"));
    }
    *guard = None;
    clear_load_error();
    let ordering = resolve_lora_ordering(adapter, filename).map_err(|error| {
        let message = format!("LoRA 로드 실패 ({key}): {error}");
        record_load_error(message.clone());
        progress(format!("❌ LoRA 로드 실패: {error}"));
        message
    })?;
    progress(format!("🔄 {filename} + LoRA 어댑터 로드 중..."));
    let base = GgufModelBuilder::new(model_dir.to_string(), vec![filename.to_string()]);
    let model =
        catch_load(GgufLoraModelBuilder::from_gguf_model_builder(base, adapter, ordering).build())
            .await
            .map_err(|error| {
                let message = format!("LoRA 로드 실패 ({key}): {error}");
                record_load_error(message.clone());
                progress(format!("❌ LoRA 로드 실패: {error}"));
                message
            })?;
    *guard = Some(LoadedState {
        model: Arc::new(model),
        key,
    });
    clear_load_error();
    progress(format!("✅ {filename} + LoRA 로드 완료"));
    Ok(format!("LoRA 로드 완료: {filename}"))
}

pub async fn load_model_normal(
    model_path: &str,
    isq: IsqSetting,
    mut progress: impl FnMut(String) + Send,
) -> Result<String, String> {
    let key = format!("{model_path}+isq:{}", isq_key(&isq));
    let mut guard = engine_mutex().lock().await;
    if guard.as_ref().is_some_and(|state| state.key == key) {
        return Ok(format!("이미 로드됨: {model_path}"));
    }
    *guard = None;
    clear_load_error();
    progress(format!(
        "🔄 {model_path} BF16→ISQ {isq:?} 변환 로드 중 (RAM 여유 필요)..."
    ));
    let base = TextModelBuilder::new(model_path.to_string());
    let builder = match isq {
        IsqSetting::Auto(bits) => base.with_auto_isq(bits),
        IsqSetting::Specific(ty) => base.with_isq(ty),
    };
    let model = catch_load(builder.build()).await.map_err(|error| {
        let message = format!("BF16 ISQ 로드 실패 ({key}): {error}");
        record_load_error(message.clone());
        progress(format!("❌ 로드 실패: {error}"));
        message
    })?;
    *guard = Some(LoadedState {
        model: Arc::new(model),
        key,
    });
    clear_load_error();
    progress(format!("✅ ISQ {isq:?} 로드 완료: {model_path}"));
    Ok(format!("로드 완료: {model_path} (ISQ {isq:?})"))
}

#[cfg(test)]
mod tests {
    use super::{
        catch_load, isq_key, last_load_error, load_model_with_lora, panic_message,
        parse_isq_setting, resolve_lora_ordering, until_cancelled,
    };

    #[tokio::test]
    async fn model_loader_panic_becomes_an_error() {
        let result = catch_load(async {
            panic!("Unknown GGUF architecture `gemma4`");
            #[allow(unreachable_code)]
            Ok::<(), String>(())
        })
        .await;
        assert!(result.unwrap_err().contains("'gemma4'"));
    }

    #[tokio::test]
    async fn cancellation_wakes_without_stream_output() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        use std::time::Duration;
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let task =
            tokio::spawn(
                async move { until_cancelled(&signal, std::future::pending::<()>()).await },
            );
        tokio::time::sleep(Duration::from_millis(10)).await;
        cancel.store(true, Ordering::Relaxed);
        let result = tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, None);
        assert_eq!(
            until_cancelled(&AtomicBool::new(false), async { 42 }).await,
            Some(42)
        );
        assert_eq!(
            until_cancelled(&AtomicBool::new(true), async { 42 }).await,
            None
        );
    }

    #[test]
    fn unsupported_gguf_panic_explains_architecture() {
        let message = String::from("called unwrap: Unknown GGUF architecture `gemma4`");
        assert!(panic_message(&message).contains("'gemma4'"));
        assert!(panic_message(&message).contains("지원하지 않습니다"));
        assert!(panic_message(&"other error").contains("예기치 않은 오류"));
    }

    #[test]
    fn isq_keys_match_user_facing_settings() {
        for value in [
            "Auto2", "Auto3", "Auto4", "Auto5", "Auto6", "Auto8", "Q2K", "Q3K", "Q4_0", "Q4K",
            "Q5_0", "Q5K", "Q6K", "Q8_0", "Q8K", "HQQ4", "HQQ8",
        ] {
            assert_eq!(isq_key(&parse_isq_setting(value).unwrap()), value);
        }
        assert_eq!(isq_key(&parse_isq_setting("Q4_K_M").unwrap()), "Q4K");
    }

    #[test]
    fn missing_ordering_uses_base_model_name() {
        let ordering = resolve_lora_ordering("nonexistent_adapter_path_xyz", "model.gguf").unwrap();
        assert_eq!(ordering.base_model_id, "model.gguf");
        assert!(ordering.adapters.is_none());
    }

    #[test]
    fn malformed_ordering_reports_error() {
        let directory =
            std::env::temp_dir().join(format!("lum-lora-ordering-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("ordering.json"), "{").unwrap();
        assert!(resolve_lora_ordering(directory.to_str().unwrap(), "model.gguf").is_err());
        std::fs::remove_file(directory.join("ordering.json")).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[tokio::test]
    async fn malformed_ordering_records_and_reports_load_error() {
        let directory =
            std::env::temp_dir().join(format!("lum-lora-load-error-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("ordering.json"), "{").unwrap();
        let mut progress = Vec::new();
        let result = load_model_with_lora(
            "model-dir",
            "model.gguf",
            directory.to_str().unwrap(),
            |message| progress.push(message),
        )
        .await;
        let error = result.unwrap_err();
        assert!(error.contains("ordering.json 파싱 실패"));
        assert_eq!(last_load_error().as_deref(), Some(error.as_str()));
        assert!(progress
            .iter()
            .any(|message| message.contains("LoRA 로드 실패")));
        std::fs::remove_file(directory.join("ordering.json")).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn valid_ordering_preserves_adapter_order() {
        let directory = std::env::temp_dir().join(format!("lum-lora-valid-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("ordering.json"), r#"{"base_model_id":"llama3-base","order":["coder"],"layers":null,"preload_adapters":null}"#).unwrap();
        let ordering = resolve_lora_ordering(directory.to_str().unwrap(), "model.gguf").unwrap();
        assert_eq!(ordering.base_model_id, "llama3-base");
        assert_eq!(ordering.adapters, Some(vec!["coder".to_string()]));
        std::fs::remove_file(directory.join("ordering.json")).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
