//! mistral.rs 공통 엔진을 기존 Tauri 이벤트에 연결한다.
#![cfg(feature = "embedded-ai")]

use mistralrs::IsqSetting;
use std::sync::{atomic::AtomicBool, Arc};
use tauri::{AppHandle, Emitter};

pub use lum_inference::{engine_busy, infer_once, last_load_error, loaded_key, unload_model};

pub async fn load_model<R: tauri::Runtime>(
    app: &AppHandle<R>,
    model_dir: &str,
    filename: &str,
) -> Result<String, String> {
    lum_inference::load_model(model_dir, filename, |message| {
        let _ = app.emit("embed_load_progress", message);
    })
    .await
}

pub async fn load_model_with_lora<R: tauri::Runtime>(
    app: &AppHandle<R>,
    model_dir: &str,
    filename: &str,
    adapter: &str,
) -> Result<String, String> {
    lum_inference::load_model_with_lora(model_dir, filename, adapter, |message| {
        let _ = app.emit("embed_load_progress", message);
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use tauri::Listener;

    #[tokio::test]
    async fn lora_load_error_reaches_tauri_progress_listener() {
        let app = tauri::test::mock_app();
        let (sender, receiver) = mpsc::channel();
        app.listen("embed_load_progress", move |event| {
            let _ = sender.send(event.payload().to_owned());
        });
        let directory =
            std::env::temp_dir().join(format!("lum-tauri-adapter-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("ordering.json"), "{").unwrap();
        let error = load_model_with_lora(
            app.handle(),
            "missing-model",
            "model.gguf",
            directory.to_str().unwrap(),
        )
        .await
        .unwrap_err();
        assert!(error.contains("ordering.json"));
        let event = receiver
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("진행 이벤트 누락");
        assert!(event.contains("LoRA 로드 실패"));
        assert_eq!(last_load_error().as_deref(), Some(error.as_str()));
        std::fs::remove_file(directory.join("ordering.json")).unwrap();
        std::fs::remove_dir(directory).unwrap();
        unload_model().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "실제 로컬 모델과 GPU가 필요한 수동 실행 시험"]
    async fn real_model_emits_tauri_events_and_recovers_after_cancel() {
        use std::sync::atomic::Ordering;
        use std::time::Duration;
        let path = std::env::var("LUM_TEST_GGUF").expect("시험용 GGUF 경로가 필요합니다");
        let lum_model_key::ModelKey::Gguf {
            model_dir,
            gguf_file,
        } = lum_model_key::ModelKey::parse(&path).expect("시험 모델 경로 형식 오류")
        else {
            panic!("GGUF 모델이 필요합니다");
        };
        let app = tauri::test::mock_app();
        let (progress_tx, progress_rx) = mpsc::channel();
        app.listen("embed_load_progress", move |event| {
            let _ = progress_tx.send(event.payload().to_owned());
        });
        tokio::time::timeout(
            Duration::from_secs(180),
            load_model(app.handle(), &model_dir, &gguf_file),
        )
        .await
        .expect("모델 로드 시간 초과")
        .expect("모델 로드 실패");
        assert!(progress_rx
            .try_iter()
            .any(|message| message.contains("로드 완료")));
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_signal = cancel.clone();
        let (first_tx, first_rx) = mpsc::channel();
        app.listen("lum_test_cancel_token", move |event| {
            let _ = first_tx.send(event.payload().to_owned());
            cancel_signal.store(true, Ordering::Relaxed);
        });
        let first = tokio::time::timeout(
            Duration::from_secs(120),
            infer_stream(
                app.handle(),
                "숫자 1부터 1000까지 차례로 적어 주세요.",
                &cancel,
                false,
                "lum_test_cancel_token",
            ),
        )
        .await
        .expect("중단 시험 시간 초과")
        .expect("추론 실패");
        assert!(cancel.load(Ordering::Relaxed));
        assert!(!first.is_empty());
        assert!(first_rx.try_recv().is_ok());
        let (second_tx, second_rx) = mpsc::channel();
        app.listen("lum_test_retry_token", move |event| {
            let _ = second_tx.send(event.payload().to_owned());
        });
        let second_cancel = Arc::new(AtomicBool::new(false));
        let answer = tokio::time::timeout(
            Duration::from_secs(120),
            infer_stream(
                app.handle(),
                "한 단어로 인사해 주세요.",
                &second_cancel,
                false,
                "lum_test_retry_token",
            ),
        )
        .await
        .expect("재추론 시간 초과")
        .expect("재추론 실패");
        let tokens: String = second_rx
            .try_iter()
            .map(|value| serde_json::from_str::<String>(&value).expect("토큰 이벤트 형식 오류"))
            .collect();
        assert!(!answer.is_empty());
        assert_eq!(tokens, answer);
        unload_model().await;
    }
}

pub async fn load_model_normal(
    app: &AppHandle,
    model_path: &str,
    isq: IsqSetting,
) -> Result<String, String> {
    lum_inference::load_model_normal(model_path, isq, |message| {
        let _ = app.emit("embed_load_progress", message);
    })
    .await
}

pub async fn infer_stream<R: tauri::Runtime>(
    app: &AppHandle<R>,
    prompt: &str,
    cancel: &Arc<AtomicBool>,
    show_reasoning: bool,
    event_name: &str,
) -> Result<String, String> {
    lum_inference::infer_stream(prompt, cancel, show_reasoning, |token| {
        let _ = app.emit(event_name, token);
    })
    .await
}
