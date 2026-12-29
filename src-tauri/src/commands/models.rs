use crate::commands::config::load_config;
use crate::error::{LumError, Result};
use crate::platform;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{command, AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub type DownloadCancelMap = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

/// HF API(파일 목록) 응답 본문 상한 — 비정상적으로 큰 응답으로 인한 메모리 소진 방지.
pub(crate) const HF_API_RESPONSE_LIMIT_BYTES: usize = 8 * 1024 * 1024;
const HF_DOWNLOAD_MAX_REDIRECTS: usize = 5;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LocalModel {
    pub id: String,
    pub size_mb: f64,
    pub path: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct DownloadProgress {
    pub repo_id: String,
    pub file: String,
    pub downloaded: u64,
    pub total: u64,
    pub done: bool,
    pub cancelled: bool,
}

#[derive(Debug, Deserialize)]
struct HfFileEntry {
    #[serde(rename = "type")]
    file_type: String,
    path: String,
}

/// HF API가 반환한 파일 경로를 모델 디렉터리 안전 경로로 변환한다.
fn model_file_destination(out_dir: &std::path::Path, rel_path: &str) -> Result<PathBuf> {
    crate::path_guard::safe_relative_target_within(out_dir, rel_path).map_err(LumError::Security)
}

fn models_dir() -> Result<PathBuf> {
    Ok(platform::default_models_dir())
}

fn dir_size_mb(path: &PathBuf) -> f64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    total += m.len();
                }
            }
        }
    }
    total as f64 / 1024.0 / 1024.0
}

#[command]
pub async fn list_local_models() -> Result<Vec<LocalModel>> {
    let dir = models_dir()?;
    if !dir.exists() {
        return Ok(vec![]);
    }

    let mut models = vec![];
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let id = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            models.push(LocalModel {
                id,
                size_mb: dir_size_mb(&path),
                path: path.to_string_lossy().to_string(),
            });
        }
    }
    Ok(models)
}

#[derive(Debug, Deserialize)]
pub struct RepoQuery {
    pub repo_id: String,
    pub revision: String,
    /// GGUF 단일 파일 프리셋이면 Some(파일명) — BF16 리포는 None (config.json 체크)
    pub gguf_file: Option<String>,
}

/// HF API HTTP 코드 → ModelManager에 표시할 status 라벨 매핑.
/// 인라인 match로 두면 401/403의 "gated" 의미 구분이 사라지기 쉬움 → 별도 함수로 회귀 가드.
fn classify_repo_http_code(code: u16) -> &'static str {
    match code {
        200 => "alive",
        401 | 403 => "gated", // gated 모델 — HF 토큰 입력하면 받을 수 있음
        404 => "dead",        // 리포지토리/revision 없음
        _ => "error",
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct RepoStatus {
    pub repo_id: String,
    pub revision: String,
    /// "alive" | "gated" | "dead" | "error"
    pub status: String,
    pub http_code: u16,
}

/// HF repo + revision 실제 다운로드 가능 여부 확인 — ModelManager 갱신 버튼용.
/// `/api/models/{}/tree/{}` 는 게이트 모델도 200을 반환 → 실제 파일(config.json) HEAD로
/// 다운로드 가능 여부를 정확히 판별. 병렬 5개 배치, hf_token 있으면 헤더 첨부.
#[command]
pub async fn check_repo_status(repos: Vec<RepoQuery>) -> Result<Vec<RepoStatus>> {
    let token = load_config().ok().and_then(|c| c.hf_token);
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(15))
        .redirect(crate::http_client::https_redirect_policy(
            HF_DOWNLOAD_MAX_REDIRECTS,
        ))
        .user_agent("LUM-Terminal")
        .build()
        .map_err(|e| LumError::Network(e.to_string()))?;

    let token_arc = std::sync::Arc::new(token);
    let client_arc = std::sync::Arc::new(client);

    let results: Vec<RepoStatus> = futures_util::stream::iter(repos.into_iter())
        .map(|q| {
            let client = client_arc.clone();
            let token = token_arc.clone();
            async move {
                // 실제 파일 HEAD — 게이트 모델 정확 판별.
                // GGUF 프리셋은 gguf_file 사용, BF16은 config.json
                let check_file = q.gguf_file.as_deref().unwrap_or("config.json");
                let url = format!(
                    "https://huggingface.co/{}/resolve/{}/{}",
                    q.repo_id, q.revision, check_file
                );
                let mut req = client.head(&url);
                if let Some(ref t) = *token {
                    req = req.header("Authorization", format!("Bearer {}", t));
                }
                let (status, code) = match req.send().await {
                    Ok(resp) => {
                        let code = resp.status().as_u16();
                        (classify_repo_http_code(code).to_string(), code)
                    }
                    Err(_) => ("error".to_string(), 0),
                };
                RepoStatus {
                    repo_id: q.repo_id,
                    revision: q.revision,
                    status,
                    http_code: code,
                }
            }
        })
        .buffer_unordered(5)
        .collect()
        .await;

    Ok(results)
}

#[command]
pub async fn delete_model(model_id: String) -> Result<()> {
    // 경로 검증 — `../..`나 절대경로로 홈/루트를 통째로 지우는 사고 방지.
    // 같은 파일의 mistral_setup::delete_mistral_model과 동일한 정책.
    let root = models_dir()?;
    let dir = crate::path_guard::safe_join_child(&root, &model_id).map_err(LumError::Security)?;
    if dir.exists() {
        // canonicalize 후 루트 하위인지 재확인 — 폴더 심볼릭 링크로 밖을 가리키는 경우 차단.
        let canonical_root =
            std::fs::canonicalize(&root).map_err(|e| LumError::Io(e.to_string()))?;
        let canonical_dir = std::fs::canonicalize(&dir).map_err(|e| LumError::Io(e.to_string()))?;
        crate::path_guard::ensure_within(&canonical_root, &canonical_dir)
            .map_err(LumError::Security)?;
        std::fs::remove_dir_all(&canonical_dir)?;
    }
    Ok(())
}

#[command]
pub async fn cancel_download(
    repo_id: String,
    cancel_map: tauri::State<'_, DownloadCancelMap>,
) -> Result<()> {
    if let Ok(map) = cancel_map.lock() {
        if let Some(flag) = map.get(&repo_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[command]
pub async fn download_model(
    app: AppHandle,
    repo_id: String,
    revision: Option<String>,
    hf_token: Option<String>,
    cancel_map: tauri::State<'_, DownloadCancelMap>,
) -> Result<()> {
    let rev = revision.unwrap_or_else(|| "main".to_string());

    let token: Option<String> = hf_token.filter(|t| !t.is_empty()).or_else(|| {
        load_config()
            .ok()
            .and_then(|c| c.hf_token)
            .filter(|t| !t.is_empty())
    });

    // 취소 플래그 등록
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancel_map.lock().unwrap();
        map.insert(repo_id.clone(), cancel_flag.clone());
    }

    let emit_done = |cancelled: bool| {
        let _ = app.emit(
            "model_download_progress",
            DownloadProgress {
                repo_id: repo_id.clone(),
                file: String::new(),
                downloaded: 0,
                total: 0,
                done: true,
                cancelled,
            },
        );
    };

    let cleanup = |cancel_map: &tauri::State<'_, DownloadCancelMap>| {
        if let Ok(mut map) = cancel_map.lock() {
            map.remove(&repo_id);
        }
    };

    let api_client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(60))
        .redirect(crate::http_client::https_redirect_policy(
            HF_DOWNLOAD_MAX_REDIRECTS,
        ))
        .user_agent("LUM-Terminal")
        .build()
        .map_err(|e| LumError::Network(e.to_string()))?;
    let dl_client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .read_timeout(std::time::Duration::from_secs(60))
        .redirect(crate::http_client::https_redirect_policy(
            HF_DOWNLOAD_MAX_REDIRECTS,
        ))
        .user_agent("LUM-Terminal")
        .build()
        .map_err(|e| LumError::Network(e.to_string()))?;

    // repo_id에 `..`/절대경로/백슬래시가 섞이면 모델 루트 밖에 파일을 쓰게 된다.
    // 기존 모델 폴더가 심볼릭 링크여도 모델 루트 밖 쓰기를 차단한다.
    let folder_name = crate::path_guard::repo_folder_name(&repo_id).map_err(LumError::Security)?;
    let out_dir = crate::path_guard::prepare_child_dir(&models_dir()?, &folder_name)
        .map_err(LumError::Security)?;

    let api_url = format!("https://huggingface.co/api/models/{}/tree/{}", repo_id, rev);
    let mut req = api_client.get(&api_url);
    if let Some(ref t) = token {
        req = req.header("Authorization", format!("Bearer {}", t));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| LumError::Network(format!("HuggingFace 연결 실패: {}", e)))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let hint = match status.as_u16() {
            401 | 403 => " — 인증이 필요한 모델입니다. 위의 HuggingFace 토큰 입력란에 토큰을 입력한 후 다시 시도하세요.",
            404 => " — 리포지토리 또는 revision이 존재하지 않습니다.",
            429 => " — 요청 횟수 초과. 잠시 후 다시 시도하세요.",
            _ => "",
        };
        cleanup(&cancel_map);
        return Err(LumError::Network(format!(
            "HuggingFace API {} 오류{}",
            status, hint
        )));
    }

    let files: Vec<HfFileEntry> =
        crate::http_client::read_json_limited(resp, HF_API_RESPONSE_LIMIT_BYTES)
            .await
            .map_err(|e| LumError::Network(format!("파일 목록 파싱 실패: {}", e)))?;

    let file_entries: Vec<&HfFileEntry> = files.iter().filter(|f| f.file_type == "file").collect();
    if file_entries.is_empty() {
        cleanup(&cancel_map);
        return Err(LumError::Network(format!(
            "'{}/{}' 브랜치에 파일이 없습니다. revision 이름을 확인하세요.",
            repo_id, rev
        )));
    }

    // 다운로드 전에 모든 파일 경로를 검증 — HF 응답이 `..`/절대경로/백슬래시로
    // 모델 디렉터리 밖을 가리키면 아무 파일도 쓰기 전에 중단한다.
    let mut planned: Vec<(&HfFileEntry, PathBuf)> = Vec::with_capacity(file_entries.len());
    for entry in file_entries {
        match model_file_destination(&out_dir, &entry.path) {
            Ok(out_path) => planned.push((entry, out_path)),
            Err(e) => {
                let _ = tokio::fs::remove_dir_all(&out_dir).await;
                cleanup(&cancel_map);
                return Err(e);
            }
        }
    }

    for (file_entry, out_path) in &planned {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = tokio::fs::remove_dir_all(&out_dir).await;
            cleanup(&cancel_map);
            emit_done(true);
            return Ok(());
        }

        let file_name = file_entry.path.clone();
        let file_url = format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            repo_id, rev, file_entry.path
        );

        let mut dl_req = dl_client.get(&file_url);
        if let Some(ref t) = token {
            dl_req = dl_req.header("Authorization", format!("Bearer {}", t));
        }

        let response = match dl_req.send().await {
            Ok(response) => response,
            Err(e) => {
                let _ = tokio::fs::remove_dir_all(&out_dir).await;
                cleanup(&cancel_map);
                return Err(LumError::Network(format!(
                    "파일 다운로드 실패 ({}): {}",
                    file_name, e
                )));
            }
        };

        if !response.status().is_success() {
            cleanup(&cancel_map);
            return Err(LumError::Network(format!(
                "파일 다운로드 오류 {} ({})",
                response.status(),
                file_name
            )));
        }

        let expected_len = response.content_length();
        let total = expected_len.unwrap_or(0);
        if let Some(parent) = out_path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| LumError::Io(e.to_string()))?;
        }
        let tmp_name = out_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download");
        let tmp_path =
            out_path.with_file_name(format!(".{}.lum-part-{}", tmp_name, std::process::id()));
        let mut cancelled = false;
        let write_result: Result<()> = async {
            let mut file = tokio::fs::File::create(&tmp_path)
                .await
                .map_err(|e| LumError::Io(e.to_string()))?;
            let mut downloaded = 0u64;
            let mut last_emit = 0u64;
            let mut stream = response.bytes_stream();

            while let Some(chunk) = stream.next().await {
                if cancel_flag.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let chunk = chunk.map_err(|e| LumError::Network(e.to_string()))?;
                downloaded += chunk.len() as u64;
                file.write_all(&chunk)
                    .await
                    .map_err(|e| LumError::Io(e.to_string()))?;

                if downloaded - last_emit >= 512 * 1024 {
                    last_emit = downloaded;
                    let _ = app.emit(
                        "model_download_progress",
                        DownloadProgress {
                            repo_id: repo_id.clone(),
                            file: file_name.clone(),
                            downloaded,
                            total,
                            done: false,
                            cancelled: false,
                        },
                    );
                }
            }

            if cancelled {
                return Err(LumError::Network("cancelled".into()));
            }
            crate::http_client::verify_download_complete(downloaded, expected_len)
                .map_err(LumError::Network)?;
            file.flush()
                .await
                .map_err(|e| LumError::Io(e.to_string()))?;
            file.sync_all()
                .await
                .map_err(|e| LumError::Io(e.to_string()))?;
            drop(file);
            tokio::fs::rename(&tmp_path, out_path)
                .await
                .map_err(|e| LumError::Io(format!("모델 파일 교체 실패: {e}")))?;
            let _ = app.emit(
                "model_download_progress",
                DownloadProgress {
                    repo_id: repo_id.clone(),
                    file: file_name.clone(),
                    downloaded,
                    total,
                    done: false,
                    cancelled: false,
                },
            );
            Ok(())
        }
        .await;

        if cancelled {
            let _ = tokio::fs::remove_dir_all(&out_dir).await;
            cleanup(&cancel_map);
            emit_done(true);
            return Ok(());
        }
        if let Err(e) = write_result {
            let _ = tokio::fs::remove_dir_all(&out_dir).await;
            cleanup(&cancel_map);
            return Err(e);
        }
    }

    cleanup(&cancel_map);
    emit_done(false);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_repo_http_code_alive_200() {
        assert_eq!(classify_repo_http_code(200), "alive");
    }

    #[test]
    fn classify_repo_http_code_gated_401_and_403() {
        // 401/403은 둘 다 gated — HF 토큰 입력하면 받을 수 있는 상태.
        // 만약 둘 중 하나만 분기되면 사용자에게 잘못된 안내 (사라짐 vs 게이트).
        assert_eq!(classify_repo_http_code(401), "gated");
        assert_eq!(classify_repo_http_code(403), "gated");
    }

    #[test]
    fn model_file_destination_는_경로_traversal을_거부한다() {
        let base = std::path::Path::new("/tmp/models/org--repo");
        assert_eq!(
            model_file_destination(base, "config.json").unwrap(),
            base.join("config.json")
        );
        assert_eq!(
            model_file_destination(base, "sub/model.safetensors").unwrap(),
            base.join("sub").join("model.safetensors")
        );
        assert!(model_file_destination(base, "../evil.txt").is_err());
        assert!(model_file_destination(base, "/etc/passwd").is_err());
        assert!(model_file_destination(base, "a\\b.txt").is_err());
        assert!(model_file_destination(base, "a/../../evil.txt").is_err());
    }

    #[test]
    fn classify_repo_http_code_dead_404() {
        // 오늘 EXAONE bartowski 라인 6개가 모두 401이 아닌 404였으면 sin gated 안내됐을 것.
        // bartowski는 401(gated)이라 토큰 안내했고, 진짜 404는 가짜 ID 케이스 (사라짐).
        assert_eq!(classify_repo_http_code(404), "dead");
    }

    #[test]
    fn classify_repo_http_code_other_falls_back_to_error() {
        // 5xx, 429 (rate limit), 그 외 모두 "error" — 사용자에게 재시도 권장
        assert_eq!(classify_repo_http_code(500), "error");
        assert_eq!(classify_repo_http_code(503), "error");
        assert_eq!(classify_repo_http_code(429), "error");
        assert_eq!(classify_repo_http_code(0), "error");
    }
}
