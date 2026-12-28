//! 업데이트 확인 — GitHub Releases API만 사용한다.
//!
//! 개인 사용/수동 배포 용도라 인앱 자동 설치(서명 키 필요)는 사용하지 않는다.
//! 새 버전이 있으면 릴리스 페이지 URL을 프론트에 반환하고, 사용자가 브라우저에서
//! 직접 내려받는다. Tauri updater 플러그인/서명 키 의존성을 제거해 배포를 단순화했다.

use serde::Serialize;
use std::time::Duration;

const GITHUB_API: &str = "https://api.github.com/repos/Code2731/Lum/releases/latest";
const UPDATE_API_RESPONSE_LIMIT_BYTES: usize = 512 * 1024;

#[derive(Serialize)]
pub struct VersionInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    pub release_url: String,
    pub release_name: String,
}

#[tauri::command]
pub async fn check_for_update() -> Result<VersionInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(crate::http_client::https_redirect_policy(5))
        .user_agent("LUM-Terminal")
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(GITHUB_API)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub Releases API 오류: {}", response.status()));
    }
    let resp: serde_json::Value =
        crate::http_client::read_json_limited(response, UPDATE_API_RESPONSE_LIMIT_BYTES).await?;

    let tag = resp["tag_name"]
        .as_str()
        .unwrap_or("")
        .trim_start_matches('v');
    let release_url = resp["html_url"].as_str().unwrap_or("").to_string();
    let release_name = resp["name"].as_str().unwrap_or(tag).to_string();

    Ok(VersionInfo {
        has_update: is_newer(tag, &current),
        latest: tag.to_string(),
        current,
        release_url,
        release_name,
    })
}

fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let mut it = s.splitn(3, '.').map(|p| p.parse::<u32>().unwrap_or(0));
        (
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_major_version() {
        assert!(is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.9.9", "2.0.0"));
    }

    #[test]
    fn newer_minor_version() {
        assert!(is_newer("1.1.0", "1.0.9"));
        assert!(!is_newer("1.0.9", "1.1.0"));
    }

    #[test]
    fn newer_patch_version() {
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.1"));
    }

    #[test]
    fn same_version_is_not_newer() {
        assert!(!is_newer("1.0.0", "1.0.0"));
    }

    #[test]
    fn malformed_version_treated_as_zero() {
        assert!(!is_newer("invalid", "0.0.1"));
        assert!(is_newer("0.0.1", "invalid"));
    }

    #[test]
    fn partial_version_string() {
        assert!(is_newer("2.0", "1.9.9"));
        assert!(!is_newer("1.9.9", "2.0"));
    }
}
