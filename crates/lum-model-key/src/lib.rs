//! 기존 LUM 설정에 저장된 모델 키를 해석한다.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelKey {
    Gguf {
        model_dir: String,
        gguf_file: String,
    },
    Lora {
        model_dir: String,
        gguf_file: String,
        lora_adapter: String,
    },
    Isq {
        model_path: String,
        isq_type: String,
    },
}

impl ModelKey {
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim();
        if key.is_empty() {
            return None;
        }
        if let Some((base, adapter)) = key.split_once("+lora:") {
            let (model_dir, gguf_file) = split_model_file(base)?;
            let adapter = adapter.trim();
            if adapter.is_empty() {
                return None;
            }
            return Some(Self::Lora {
                model_dir,
                gguf_file,
                lora_adapter: adapter.to_owned(),
            });
        }
        if let Some((base, isq)) = key.split_once("+isq:") {
            let (base, isq) = (base.trim(), isq.trim());
            if base.is_empty() || isq.is_empty() {
                return None;
            }
            return Some(Self::Isq {
                model_path: base.to_owned(),
                isq_type: isq.to_owned(),
            });
        }
        let (model_dir, gguf_file) = split_model_file(key)?;
        Some(Self::Gguf {
            model_dir,
            gguf_file,
        })
    }
}

fn split_model_file(path: &str) -> Option<(String, String)> {
    let idx = path.rfind(['/', '\\'])?;
    // 루트의 구분자를 보존해야 절대 경로가 드라이브 상대 경로로 바뀌지 않는다.
    let is_root = idx == 0
        || (idx == 2 && path.as_bytes()[0].is_ascii_alphabetic() && path.as_bytes()[1] == b':');
    let dir_end = if is_root { idx + 1 } else { idx };
    let (dir, file) = (path[..dir_end].trim(), path[idx + 1..].trim());
    if dir.is_empty() || file.is_empty() {
        return None;
    }
    Some((dir.to_owned(), file.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::ModelKey;

    #[test]
    fn parses_windows_and_unix_gguf_paths() {
        assert_eq!(
            ModelKey::parse(r"D:\모델\folder/model.gguf"),
            Some(ModelKey::Gguf {
                model_dir: r"D:\모델\folder".into(),
                gguf_file: "model.gguf".into(),
            })
        );
        assert_eq!(
            ModelKey::parse("/models/model.gguf"),
            Some(ModelKey::Gguf {
                model_dir: "/models".into(),
                gguf_file: "model.gguf".into(),
            })
        );
    }

    #[test]
    fn preserves_root_separators() {
        for (key, directory) in [
            (r"C:\model.gguf", "C:\\"),
            ("D:/model.gguf", "D:/"),
            ("/model.gguf", "/"),
        ] {
            assert_eq!(
                ModelKey::parse(key),
                Some(ModelKey::Gguf {
                    model_dir: directory.into(),
                    gguf_file: "model.gguf".into(),
                })
            );
        }
    }

    #[test]
    fn parses_lora_and_isq_without_confusing_formats() {
        assert_eq!(
            ModelKey::parse("/models/a.gguf+lora:/adapters/b"),
            Some(ModelKey::Lora {
                model_dir: "/models".into(),
                gguf_file: "a.gguf".into(),
                lora_adapter: "/adapters/b".into(),
            })
        );
        assert_eq!(
            ModelKey::parse("/models/base+isq:Auto(4)"),
            Some(ModelKey::Isq {
                model_path: "/models/base".into(),
                isq_type: "Auto(4)".into(),
            })
        );
    }

    #[test]
    fn rejects_incomplete_keys() {
        for key in [
            "",
            "model.gguf",
            "/models/",
            "/models/a.gguf+lora:",
            "+isq:Q4",
            "/models/a+isq:",
        ] {
            assert_eq!(ModelKey::parse(key), None, "{key}");
        }
    }
}
