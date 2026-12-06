use std::path::PathBuf;
use std::sync::OnceLock;

/// 홈 디렉토리 해석. 실패 시 CWD에 비밀/설정을 떨어뜨리지 않도록
/// OS data 디렉터리 → 임시 디렉터리 순으로 폴백한다.
pub fn home_dir() -> PathBuf {
    if let Some(home) = dirs::home_dir() {
        return home;
    }
    if let Some(data) = dirs::data_local_dir() {
        return data.join("lum");
    }
    let fallback = std::env::temp_dir().join("lum-home");
    eprintln!(
        "home_dir 해석 실패 — 임시 경로를 사용합니다: {}",
        fallback.display()
    );
    fallback
}

/// TabbyAPI 기본 모델 경로 ~/tabby/models
pub fn default_models_dir() -> PathBuf {
    home_dir().join("tabby").join("models")
}

/// 기본 셸 — 최초 호출 시 한 번만 결정하고 이후 캐시
pub fn default_shell() -> &'static str {
    static SHELL: OnceLock<String> = OnceLock::new();
    SHELL.get_or_init(|| {
        #[cfg(windows)]
        {
            if which_exists("pwsh") {
                return "pwsh".to_string();
            }
            if which_exists("powershell") {
                return "powershell".to_string();
            }
            "cmd.exe".to_string()
        }
        #[cfg(not(windows))]
        {
            std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
        }
    })
}

#[cfg(windows)]
fn which_exists(name: &str) -> bool {
    std::process::Command::new("where")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
