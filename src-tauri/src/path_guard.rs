//! 공용 경로 안전 가드.
//!
//! Tauri 본체(React 에이전트·편집 엔진·모델 관리)와 외부 MCP 서버가 **동일한 정책**을
//! 공유하도록 경로 검증 로직을 한 곳에 모은다. 이전에는 `react_agent::validate_safe_path`
//! 만 경로를 검증하고 읽기 도구·모델 삭제·HF 다운로드·MCP 서버는 검증이 없어
//! "임의 읽기 → 임의 삭제/유출" 체인이 성립했다.
//!
//! 정책:
//! - 모든 경로는 canonicalize 후 기준 루트(cwd/모델 디렉터리/MCP 루트) 하위여야 한다.
//! - cwd 기준 첫 컴포넌트가 `.git`, `node_modules` 등이면 거부한다.
//! - `.lum_*` 내부 데이터는 절대 건드리지 않는다.
//! - SSH 키·클라우드 자격증명·`.env` 같은 민감 파일은 읽지 않는다.

use std::path::{Component, Path, PathBuf};

/// cwd 기준 첫 컴포넌트가 이 이름이면 거부.
pub const FORBIDDEN_PREFIXES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".lum_squads",
    ".lum_lora_runs",
    ".lum_mistral_models",
];

/// 읽기 금지 민감 파일 이름(소문자). `.env.example` 등 템플릿은 허용.
const SENSITIVE_FILE_NAMES: &[&str] = &[
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".netrc",
    ".npmrc",
    "credentials",
    "credentials.json",
    ".env",
];

/// 읽기 금지 확장자(소문자).
const SENSITIVE_EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx"];

/// cwd 기준 첫 컴포넌트가 금지 목록이거나 `.lum_` 내부면 true.
pub fn is_forbidden_first_component(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    FORBIDDEN_PREFIXES.iter().any(|p| n == *p) || n.starts_with(".lum_")
}

/// 민감 파일(키/자격증명/환경변수) 여부. 템플릿 파일은 false.
pub fn is_sensitive_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // `.env.example` / `.env.sample` / `.env.template` 은 값이 없으므로 허용.
    if n.ends_with(".env.example") || n.ends_with(".env.sample") || n.ends_with(".env.template") {
        return false;
    }
    if SENSITIVE_FILE_NAMES.iter().any(|s| n == *s) {
        return true;
    }
    // .env.local, .env.production 등.
    if n.starts_with(".env.") {
        return true;
    }
    if let Some(ext) = Path::new(&n).extension().and_then(|e| e.to_str()) {
        if SENSITIVE_EXTENSIONS.contains(&ext) {
            return true;
        }
    }
    false
}

/// 단일 경로 컴포넌트(폴더/파일 이름) 검증. 구분자·`..`·Windows ADS(`:`) 거부.
pub fn validate_single_component(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("이름이 비어있습니다".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err(format!("허용되지 않는 이름: {name}"));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!("경로 구분자를 포함할 수 없습니다: {name}"));
    }
    if name.contains(':') {
        return Err(format!("':' 문자는 허용되지 않습니다: {name}"));
    }
    if name.contains('\0') {
        return Err("NUL 문자는 허용되지 않습니다".to_string());
    }
    Ok(())
}

/// 기준 디렉터리 아래 단일 이름을 안전하게 결합한다.
pub fn safe_join_child(base: &Path, name: &str) -> Result<PathBuf, String> {
    validate_single_component(name)?;
    Ok(base.join(name))
}

/// HF repo_id(`org/repo`)를 로컬 폴더명(`org--repo`)으로 변환하되 경로 탈출을 거부.
pub fn repo_folder_name(repo_id: &str) -> Result<String, String> {
    let trimmed = repo_id.trim();
    if trimmed.is_empty() {
        return Err("repo_id가 비어있습니다".to_string());
    }
    let mut segments = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!("잘못된 repo_id입니다: {repo_id}"));
        }
        if seg.contains('\\') || seg.contains(':') || seg.contains('\0') {
            return Err(format!("잘못된 repo_id입니다: {repo_id}"));
        }
        segments.push(seg);
    }
    Ok(segments.join("--"))
}

/// HF가 반환한 상대 파일 경로를 기준 디렉터리에 안전하게 결합.
/// 절대경로, `..`, Windows 드라이브/ADS, 백슬래시를 모두 거부한다.
pub fn safe_relative_join(base: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() {
        return Err("상대 경로가 비어있습니다".to_string());
    }
    if rel.contains('\\') || rel.contains(':') || rel.contains('\0') {
        return Err(format!("허용되지 않는 경로 요소: {rel}"));
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(format!("절대 경로는 허용되지 않습니다: {rel}"));
    }
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(format!("허용되지 않는 경로 요소: {rel}")),
        }
    }
    Ok(base.join(rel_path))
}

/// canonical target이 canonical base 하위인지 검사.
pub fn ensure_within(base_canonical: &Path, target_canonical: &Path) -> Result<(), String> {
    if target_canonical.starts_with(base_canonical) {
        Ok(())
    } else {
        Err(format!(
            "허용된 루트 밖의 경로입니다 (base={}, target={})",
            base_canonical.display(),
            target_canonical.display()
        ))
    }
}

/// cwd 기준 상대 경로의 첫 컴포넌트가 금지 목록이면 거부.
pub fn ensure_not_forbidden_rel(
    base_canonical: &Path,
    target_canonical: &Path,
) -> Result<(), String> {
    let rel = target_canonical
        .strip_prefix(base_canonical)
        .map_err(|_| "경로 검증 내부 오류".to_string())?;
    if let Some(Component::Normal(first)) = rel.components().next() {
        let first_str = first.to_string_lossy();
        if is_forbidden_first_component(&first_str) {
            return Err(format!("금지 경로입니다: {first_str}"));
        }
    }
    Ok(())
}

/// 존재하는 경로를 canonicalize한 뒤 기준 루트 하위인지 + 금지 prefix인지 검증.
/// 읽기/디렉터리 목록처럼 대상이 이미 존재해야 하는 경로에 사용한다.
pub fn validate_existing_within(path: &Path, base: &Path) -> Result<PathBuf, String> {
    let canonical_base = std::fs::canonicalize(base)
        .map_err(|e| format!("기준 경로 해석 실패: {} ({e})", base.display()))?;
    let canonical_target = std::fs::canonicalize(path)
        .map_err(|e| format!("경로 해석 실패: {} ({e})", path.display()))?;
    ensure_within(&canonical_base, &canonical_target)?;
    ensure_not_forbidden_rel(&canonical_base, &canonical_target)?;
    Ok(canonical_target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "lum_path_guard_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::canonicalize(&p).unwrap()
    }

    #[test]
    fn single_component_거부() {
        assert!(validate_single_component("..").is_err());
        assert!(validate_single_component("a/b").is_err());
        assert!(validate_single_component("a\\b").is_err());
        assert!(validate_single_component("C:evil").is_err());
        assert!(validate_single_component("").is_err());
        assert!(validate_single_component("Qwen--Qwen3-8B").is_ok());
    }

    #[test]
    fn repo_folder_name_정상_변환() {
        assert_eq!(repo_folder_name("Qwen/Qwen3-8B").unwrap(), "Qwen--Qwen3-8B");
        assert_eq!(repo_folder_name("gpt2").unwrap(), "gpt2");
        assert!(repo_folder_name("../etc").is_err());
        assert!(repo_folder_name("a//b").is_err());
        assert!(repo_folder_name("C:/x").is_err());
    }

    #[test]
    fn safe_relative_join_거부_traversal() {
        let base = Path::new("/tmp/base");
        assert!(safe_relative_join(base, "../evil").is_err());
        assert!(safe_relative_join(base, "/etc/passwd").is_err());
        assert!(safe_relative_join(base, "a\\b").is_err());
        assert!(safe_relative_join(base, "a/b.txt").is_ok());
    }

    #[test]
    fn sensitive_file_판정() {
        assert!(is_sensitive_file("id_rsa"));
        assert!(is_sensitive_file(".env"));
        assert!(is_sensitive_file(".env.local"));
        assert!(is_sensitive_file("server.pem"));
        assert!(!is_sensitive_file(".env.example"));
        assert!(!is_sensitive_file("Cargo.toml"));
    }

    #[test]
    fn forbidden_판정() {
        assert!(is_forbidden_first_component(".git"));
        assert!(is_forbidden_first_component(".GIT"));
        assert!(is_forbidden_first_component(".lum_config"));
        assert!(!is_forbidden_first_component("src"));
    }

    #[test]
    fn validate_existing_within_경계() {
        let root = temp_dir("root");
        let inside = root.join("src");
        std::fs::create_dir_all(&inside).unwrap();
        let file = inside.join("lib.rs");
        std::fs::write(&file, "x").unwrap();
        assert!(validate_existing_within(&file, &root).is_ok());
        assert!(validate_existing_within(&root, &root).is_ok());
        assert!(validate_existing_within(&root.join(".."), &root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
