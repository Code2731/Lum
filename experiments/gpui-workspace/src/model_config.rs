use lum_model_key::ModelKey;
use std::path::Path;

pub fn saved_external_api_base(path: &Path) -> Result<Option<String>, String> {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("기존 설정을 읽을 수 없습니다: {error}")),
    };
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("기존 설정을 읽을 수 없습니다: {error}"))?;
    if bytes.len() > 1024 * 1024 {
        return Err("기존 설정 파일이 너무 큽니다".into());
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|_| "기존 설정의 문자 형식이 올바르지 않습니다")?;
    let config: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("기존 설정 형식이 올바르지 않습니다: {error}"))?;
    if !config.is_object() {
        return Err("기존 설정은 JSON 객체여야 합니다".into());
    }
    let value = match config.get("xllm_base_url") {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(serde_json::Value::String(value)) if value.trim().is_empty() => return Ok(None),
        Some(serde_json::Value::String(value)) => value.trim(),
        _ => return Err("기존 외부 서버 주소 형식이 올바르지 않습니다".into()),
    };
    let mut url =
        reqwest::Url::parse(value).map_err(|_| "기존 외부 서버 주소가 올바르지 않습니다")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("기존 외부 서버 주소는 인증 정보와 쿼리가 없는 HTTP(S) 주소여야 합니다".into());
    }
    if !url.path().trim_end_matches('/').ends_with("/v1") {
        url.path_segments_mut()
            .map_err(|_| "기존 외부 서버 주소가 올바르지 않습니다")?
            .pop_if_empty()
            .push("v1");
    }
    Ok(Some(url.as_str().trim_end_matches('/').to_string()))
}

pub fn saved_model(path: &Path) -> Result<Option<ModelKey>, String> {
    let data = match std::fs::read_to_string(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("기존 설정을 읽을 수 없습니다: {error}")),
    };
    let value: serde_json::Value = serde_json::from_str(data.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("기존 설정 형식이 올바르지 않습니다: {error}"))?;
    if !value.is_object() {
        return Err("기존 설정은 JSON 객체여야 합니다".into());
    }
    match value.get("mistral_last_embed_key") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(key)) if key.trim().is_empty() => Ok(None),
        Some(serde_json::Value::String(key)) => ModelKey::parse(key)
            .map(Some)
            .ok_or_else(|| "저장된 내장 모델 경로 형식이 올바르지 않습니다".into()),
        _ => Err("저장된 내장 모델 경로 형식이 올바르지 않습니다".into()),
    }
}

pub fn available_models(config_path: &Path, default_root: &Path) -> Result<Vec<ModelKey>, String> {
    let root = match std::fs::read_to_string(config_path) {
        Ok(data) => {
            let value: serde_json::Value =
                serde_json::from_str(data.trim_start_matches('\u{feff}'))
                    .map_err(|error| format!("기존 설정 형식이 올바르지 않습니다: {error}"))?;
            if !value.is_object() {
                return Err("기존 설정은 JSON 객체여야 합니다".into());
            }
            match value.get("model_download_dir") {
                None | Some(serde_json::Value::Null) => default_root.to_owned(),
                Some(serde_json::Value::String(path)) if !path.trim().is_empty() => path.into(),
                _ => return Err("모델 저장 폴더 설정이 올바르지 않습니다".into()),
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => default_root.to_owned(),
        Err(error) => return Err(format!("기존 설정을 읽을 수 없습니다: {error}")),
    };
    let entries = match std::fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("모델 저장 폴더를 읽을 수 없습니다: {error}")),
    };
    let mut models = Vec::new();
    for folder in entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
    {
        let directory = folder.path();
        let files = std::fs::read_dir(&directory).map_err(|error| {
            format!(
                "모델 폴더를 읽을 수 없습니다: {}: {error}",
                directory.display()
            )
        })?;
        let mut has_safetensors = false;
        for file in files
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        {
            let name = file.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".safetensors") {
                has_safetensors = true;
            }
            if lower.ends_with(".gguf")
                && !lower.starts_with("mmproj")
                && !lower.contains("mmproj-")
            {
                models.push(ModelKey::Gguf {
                    model_dir: directory.to_string_lossy().into_owned(),
                    gguf_file: name,
                });
            }
        }
        if directory.join("config.json").is_file()
            && (has_safetensors || directory.join("model.safetensors.index.json").is_file())
        {
            models.push(ModelKey::Isq {
                model_path: directory.to_string_lossy().into_owned(),
                isq_type: "Auto4".into(),
            });
        }
    }
    models.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
    Ok(models)
}

#[cfg(any(feature = "embedded-ai", test))]
pub fn validate_model_files(key: &ModelKey) -> Result<(), String> {
    match key {
        ModelKey::Gguf {
            model_dir,
            gguf_file,
        }
        | ModelKey::Lora {
            model_dir,
            gguf_file,
            ..
        } => {
            let file = Path::new(model_dir).join(gguf_file);
            if !file.is_file() {
                return Err(format!(
                    "저장된 GGUF 모델 파일을 찾을 수 없습니다: {}",
                    file.display()
                ));
            }
            if let ModelKey::Lora { lora_adapter, .. } = key {
                if !Path::new(lora_adapter).is_dir() {
                    return Err("저장된 LoRA 어댑터 폴더를 찾을 수 없습니다".into());
                }
            }
        }
        ModelKey::Isq { model_path, .. } => {
            let directory = Path::new(model_path);
            if !directory.is_dir() {
                return Err("저장된 BF16 모델 폴더를 찾을 수 없습니다".into());
            }
            validate_bf16_files(directory)?;
        }
    }
    Ok(())
}

#[cfg(any(feature = "embedded-ai", test))]
fn validate_bf16_files(directory: &Path) -> Result<(), String> {
    use std::io::Read;
    if !directory.join("config.json").is_file() {
        return Err("BF16 모델의 config.json 파일을 찾을 수 없습니다".into());
    }
    let index = directory.join("model.safetensors.index.json");
    if index.is_file() {
        let file = std::fs::File::open(index)
            .map_err(|error| format!("BF16 가중치 목록을 읽을 수 없습니다: {error}"))?;
        let mut data = Vec::new();
        file.take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut data)
            .map_err(|error| format!("BF16 가중치 목록을 읽을 수 없습니다: {error}"))?;
        if data.len() > 8 * 1024 * 1024 {
            return Err("BF16 가중치 목록이 너무 큽니다".into());
        }
        let value: serde_json::Value = serde_json::from_slice(&data)
            .map_err(|error| format!("BF16 가중치 목록 형식이 올바르지 않습니다: {error}"))?;
        let weights = value
            .get("weight_map")
            .and_then(|value| value.as_object())
            .filter(|map| !map.is_empty())
            .ok_or("BF16 가중치 목록이 비어 있거나 올바르지 않습니다")?;
        let mut checked = std::collections::HashSet::new();
        for name in weights.values() {
            let name = name
                .as_str()
                .ok_or("BF16 가중치 파일 이름이 올바르지 않습니다")?;
            if !checked.insert(name) {
                continue;
            }
            let relative = Path::new(name);
            if name.is_empty()
                || !relative
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                return Err("BF16 가중치 파일 경로가 올바르지 않습니다".into());
            }
            if !directory.join(relative).is_file() {
                return Err(format!("BF16 가중치 파일을 찾을 수 없습니다: {name}"));
            }
        }
    } else {
        let found = std::fs::read_dir(directory)
            .map_err(|error| format!("BF16 모델 폴더를 읽을 수 없습니다: {error}"))?
            .flatten()
            .any(|entry| {
                entry.file_type().is_ok_and(|kind| kind.is_file())
                    && entry
                        .file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with(".safetensors")
            });
        if !found {
            return Err("BF16 safetensors 가중치 파일을 찾을 수 없습니다".into());
        }
    }
    Ok(())
}

pub fn status() -> String {
    let path = dirs::home_dir()
        .unwrap_or_else(|| ".".into())
        .join(".lum_config.json");
    let detail = match saved_model(&path) {
        Ok(Some(_)) => "저장된 내장 모델 설정이 있습니다".to_string(),
        Ok(None) => "저장된 내장 모델 설정이 없습니다".to_string(),
        Err(error) => error,
    };
    if cfg!(feature = "embedded-ai") {
        format!("{detail}. AI 패널에서 내장 모델을 선택할 수 있습니다")
    } else {
        format!("{detail}. 내장 AI를 사용하려면 내장 기능으로 다시 빌드하세요")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_external_server_without_credentials_or_network() {
        let path =
            std::env::temp_dir().join(format!("lum-server-config-{}.json", std::process::id()));
        assert_eq!(saved_external_api_base(&path).unwrap(), None);
        for (input, expected) in [
            ("http://127.0.0.1:8080/", "http://127.0.0.1:8080/v1"),
            (
                "https://example.com/proxy/v1/",
                "https://example.com/proxy/v1",
            ),
            ("https://example.com/proxy", "https://example.com/proxy/v1"),
        ] {
            std::fs::write(
                &path,
                serde_json::json!({"xllm_base_url":input}).to_string(),
            )
            .unwrap();
            assert_eq!(
                saved_external_api_base(&path).unwrap().as_deref(),
                Some(expected)
            );
        }
        for input in [
            "http://user:pass@localhost:8080",
            "https://example.com/?key=secret",
            "ftp://example.com",
        ] {
            std::fs::write(
                &path,
                serde_json::json!({"xllm_base_url":input}).to_string(),
            )
            .unwrap();
            assert!(saved_external_api_base(&path).is_err());
        }
        std::fs::write(&path, "{").unwrap();
        assert!(saved_external_api_base(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "실제 BF16 모델 폴더가 필요한 수동 실행 시험"]
    fn validates_real_bf16_model_files() {
        let path = std::env::var("LUM_TEST_BF16_PATH").expect("시험 모델 폴더 필요");
        let key = ModelKey::Isq {
            model_path: path,
            isq_type: "Auto4".into(),
        };
        validate_model_files(&key).unwrap();
    }

    #[test]
    fn reads_existing_key_and_reports_invalid_configuration() {
        let path =
            std::env::temp_dir().join(format!("lum-model-config-{}.json", std::process::id()));
        std::fs::write(
            &path,
            "\u{feff}{\"mistral_last_embed_key\":\"/models/a.gguf\"}",
        )
        .unwrap();
        assert!(matches!(
            saved_model(&path),
            Ok(Some(ModelKey::Gguf { .. }))
        ));
        std::fs::write(&path, "{\"mistral_last_embed_key\":42}").unwrap();
        assert!(saved_model(&path).is_err());
        std::fs::write(&path, "{").unwrap();
        assert!(saved_model(&path).is_err());
        std::fs::write(&path, "[]").unwrap();
        assert!(saved_model(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(saved_model(&path), Ok(None));
    }

    #[test]
    fn checks_saved_model_and_adapter_paths_before_loading() {
        let root = std::env::temp_dir().join(format!("lum-model-files-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let model_dir = root.to_string_lossy().into_owned();
        let adapter = root.join("adapter");
        let gguf = ModelKey::Gguf {
            model_dir: model_dir.clone(),
            gguf_file: "model.gguf".into(),
        };
        assert!(
            validate_model_files(&gguf)
                .unwrap_err()
                .contains("GGUF 모델 파일")
        );
        std::fs::write(root.join("model.gguf"), b"test").unwrap();
        assert!(validate_model_files(&gguf).is_ok());
        let lora = ModelKey::Lora {
            model_dir,
            gguf_file: "model.gguf".into(),
            lora_adapter: adapter.to_string_lossy().into_owned(),
        };
        assert!(
            validate_model_files(&lora)
                .unwrap_err()
                .contains("LoRA 어댑터")
        );
        std::fs::create_dir(&adapter).unwrap();
        assert!(validate_model_files(&lora).is_ok());
        let isq = ModelKey::Isq {
            model_path: adapter.to_string_lossy().into_owned(),
            isq_type: "Auto4".into(),
        };
        assert!(
            validate_model_files(&isq)
                .unwrap_err()
                .contains("config.json")
        );
        std::fs::write(adapter.join("config.json"), b"{}").unwrap();
        assert!(
            validate_model_files(&isq)
                .unwrap_err()
                .contains("safetensors")
        );
        std::fs::write(adapter.join("model.safetensors"), b"test").unwrap();
        assert!(validate_model_files(&isq).is_ok());
        std::fs::write(
            adapter.join("model.safetensors.index.json"),
            r#"{"weight_map":{"layer":"missing.safetensors"}}"#,
        )
        .unwrap();
        assert!(
            validate_model_files(&isq)
                .unwrap_err()
                .contains("missing.safetensors")
        );
        std::fs::write(
            adapter.join("model.safetensors.index.json"),
            r#"{"weight_map":{"layer":"../model.gguf"}}"#,
        )
        .unwrap();
        assert!(validate_model_files(&isq).unwrap_err().contains("경로"));
        std::fs::write(
            adapter.join("model.safetensors.index.json"),
            r#"{"weight_map":{"layer":"model.safetensors"}}"#,
        )
        .unwrap();
        assert!(validate_model_files(&isq).is_ok());
        std::fs::remove_file(adapter.join("model.safetensors.index.json")).unwrap();
        std::fs::remove_file(adapter.join("model.safetensors")).unwrap();
        std::fs::remove_file(adapter.join("config.json")).unwrap();
        std::fs::remove_dir(&adapter).unwrap();
        assert!(
            validate_model_files(&isq)
                .unwrap_err()
                .contains("BF16 모델 폴더")
        );
        std::fs::remove_file(root.join("model.gguf")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn discovers_gguf_models_from_configured_root_without_projectors() {
        let root = std::env::temp_dir().join(format!("lum-model-list-{}", std::process::id()));
        let folder = root.join("sample");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("model.gguf"), b"test").unwrap();
        std::fs::write(folder.join("mmproj-F16.gguf"), b"test").unwrap();
        let config = root.join("config.json");
        std::fs::write(
            &config,
            serde_json::json!({"model_download_dir":root.to_string_lossy()}).to_string(),
        )
        .unwrap();
        let models = available_models(&config, Path::new("unused")).unwrap();
        assert_eq!(models.len(), 1);
        assert!(
            matches!(&models[0], ModelKey::Gguf { gguf_file, .. } if gguf_file == "model.gguf")
        );
        std::fs::remove_file(config).unwrap();
        std::fs::remove_file(folder.join("model.gguf")).unwrap();
        std::fs::remove_file(folder.join("mmproj-F16.gguf")).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn discovers_bf16_only_with_config_and_weights_or_index() {
        let root = std::env::temp_dir().join(format!("lum-bf16-list-{}", std::process::id()));
        let folder = root.join("bf16");
        let shard = root.join("sharded");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&shard).unwrap();
        std::fs::write(folder.join("weights.safetensors"), b"test").unwrap();
        std::fs::write(shard.join("config.json"), b"{}").unwrap();
        let missing_config = root.join("no-config.json");
        assert!(available_models(&missing_config, &root).unwrap().is_empty());
        std::fs::write(folder.join("config.json"), b"{}").unwrap();
        std::fs::write(shard.join("model.safetensors.index.json"), b"{}").unwrap();
        let models = available_models(&missing_config, &root).unwrap();
        assert_eq!(models.len(), 2);
        assert!(
            models.iter().all(
                |model| matches!(model, ModelKey::Isq { isq_type, .. } if isq_type == "Auto4")
            )
        );
        for file in [
            folder.join("weights.safetensors"),
            folder.join("config.json"),
            shard.join("config.json"),
            shard.join("model.safetensors.index.json"),
        ] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(shard).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
