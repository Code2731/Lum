use anyhow::{bail, Context, Result};
use lum_model_key::ModelKey;
use mistralrs::{GgufModelBuilder, TextMessageRole, TextMessages};
use std::time::Duration;

fn needs_gemma4_projector(error: &str) -> bool {
    error.contains("GGUF architecture `gemma4` is supported only as a multimodal model")
}

async fn load_gguf(model_dir: &str, gguf_file: &str) -> Result<mistralrs::Model> {
    let make_builder = || {
        let mut builder = GgufModelBuilder::new(model_dir, vec![gguf_file]);
        if std::env::var_os("LUM_CHECK_CPU").is_some() {
            builder = builder.with_force_cpu();
        }
        if std::env::var_os("LUM_CHECK_NO_PAGED").is_some() {
            builder = builder.without_paged_attn();
        }
        if std::env::var_os("LUM_CHECK_F16").is_some() {
            builder = builder.with_dtype(mistralrs::ModelDType::F16);
        }
        if std::env::var_os("LUM_CHECK_LOG").is_some() {
            builder = builder.with_logging();
        }
        builder
    };
    match make_builder().build().await {
        Ok(model) => Ok(model),
        Err(error) if needs_gemma4_projector(&format!("{error:#}")) => {
            let projector = ["mmproj-F16.gguf", "mmproj-BF16.gguf", "mmproj-F32.gguf"]
                .into_iter()
                .find(|name| std::path::Path::new(model_dir).join(name).is_file())
                .context("모델 폴더에서 Gemma 4 멀티모달 파일을 찾을 수 없습니다")?;
            eprintln!("Gemma 4 멀티모달 파일로 다시 로딩 중");
            make_builder()
                .with_mmproj_files(vec![projector])
                .build()
                .await
        }
        Err(error) => Err(error),
    }
}

fn main() -> Result<()> {
    let mut builder = if std::env::var_os("LUM_CHECK_SINGLE_THREAD").is_some() {
        tokio::runtime::Builder::new_current_thread()
    } else {
        tokio::runtime::Builder::new_multi_thread()
    };
    builder.enable_all().build()?.block_on(run())
}

async fn run() -> Result<()> {
    let key = if let Some(path) = std::env::var_os("LUM_CHECK_GGUF") {
        ModelKey::parse(&path.to_string_lossy()).context("시험용 GGUF 경로가 올바르지 않습니다")?
    } else {
        let config = dirs::home_dir()
            .context("사용자 홈 폴더를 찾을 수 없습니다")?
            .join(".lum_config.json");
        let content =
            std::fs::read_to_string(config).context("기존 LUM 설정을 읽을 수 없습니다")?;
        let config: serde_json::Value =
            serde_json::from_str(content.trim_start_matches('\u{feff}'))?;
        config
            .get("mistral_last_embed_key")
            .and_then(|value| value.as_str())
            .and_then(ModelKey::parse)
            .context("저장된 모델 설정이 없습니다")?
    };
    let ModelKey::Gguf {
        model_dir,
        gguf_file,
    } = key
    else {
        bail!("이 실험은 저장된 GGUF 모델만 검사합니다");
    };
    anyhow::ensure!(
        std::path::Path::new(&model_dir).join(&gguf_file).is_file(),
        "저장된 GGUF 파일을 찾을 수 없습니다"
    );
    eprintln!("최신 엔진으로 저장된 GGUF 로딩 중");
    let model = tokio::time::timeout(Duration::from_secs(180), load_gguf(&model_dir, &gguf_file))
        .await
        .context("모델 로드 시간 초과")??;
    eprintln!("모델 로드 완료. 짧은 추론 중");
    let request =
        TextMessages::new().add_message(TextMessageRole::User, "한 단어로 인사해 주세요.");
    let response = tokio::time::timeout(Duration::from_secs(90), model.send_chat_request(request))
        .await
        .context("추론 시간 초과")??;
    let text = response
        .choices
        .first()
        .and_then(|choice| choice.message.content.as_deref())
        .unwrap_or_default();
    anyhow::ensure!(!text.is_empty(), "모델 응답이 비어 있습니다");
    println!("최신 엔진 GGUF 로딩 및 추론 통과");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::needs_gemma4_projector;

    #[test]
    fn retries_only_the_expected_gemma4_error() {
        assert!(needs_gemma4_projector("GGUF architecture `gemma4` is supported only as a multimodal model. Pass its companion projector"));
        assert!(!needs_gemma4_projector(
            "GGUF architecture `other` is supported only as a multimodal model"
        ));
        assert!(!needs_gemma4_projector("out of memory"));
    }
}
