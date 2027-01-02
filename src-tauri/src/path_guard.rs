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
    "id_ecdsa_sk",
    "id_ed25519_sk",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".envrc",
    ".htpasswd",
    ".dockercfg",
    "credentials",
    ".env",
];

/// 읽기 금지 확장자(소문자).
const SENSITIVE_EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx"];

/// 자격증명/키 저장소로 통상 쓰이는 민감 디렉터리 이름(소문자).
const SENSITIVE_DIR_NAMES: &[&str] = &[
    ".ssh", ".aws", ".kube", ".docker", ".gnupg", ".azure", ".gcloud",
];

/// 민감 디렉터리 이름인지 판정.
pub fn is_sensitive_dir(name: &str) -> bool {
    SENSITIVE_DIR_NAMES.contains(&name.to_ascii_lowercase().as_str())
}

/// 경로의 어느 컴포넌트라도 민감 파일/민감 디렉터리이면 true.
pub fn has_sensitive_path_component(path: &Path) -> bool {
    path.components().any(|comp| match comp {
        Component::Normal(seg) => {
            let seg = seg.to_string_lossy();
            is_sensitive_dir(&seg) || is_sensitive_file(&seg)
        }
        _ => false,
    })
}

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
    // credentials.json / credentials.yaml / credentials.txt 등 변형.
    if n.starts_with("credentials.") {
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
    if name.chars().any(|c| c.is_control()) {
        return Err("제어문자는 허용되지 않습니다".to_string());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(format!(
            "후행 점/공백이 있는 이름은 허용되지 않습니다: {name}"
        ));
    }
    // Windows 예약 디바이스 이름(CON/NUL/COM1…)은 확장자가 붙어도 예약된다.
    const RESERVED_WINDOWS_NAMES: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM1", "COM2", "COM3", "COM4", "COM5",
        "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7",
        "LPT8", "LPT9",
    ];
    let base = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_uppercase();
    if RESERVED_WINDOWS_NAMES.contains(&base.as_str()) {
        return Err(format!("Windows 예약 이름은 허용되지 않습니다: {name}"));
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
            Component::Normal(seg) => {
                let seg = seg.to_string_lossy();
                validate_single_component(&seg)?;
            }
            _ => return Err(format!("허용되지 않는 경로 요소: {rel}")),
        }
    }
    Ok(base.join(rel_path))
}

/// 모델 루트 아래에 자식 디렉터리를 준비한다.
/// 기존 경로가 심볼릭 링크면 거부하고, canonicalize 결과가 루트 하위인지 재확인한다.
pub fn prepare_child_dir(root: &Path, name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(root)
        .map_err(|e| format!("디렉터리 생성 실패 ({}): {e}", root.display()))?;
    let canonical_root = std::fs::canonicalize(root)
        .map_err(|e| format!("루트 경로 해석 실패 ({}): {e}", root.display()))?;
    let dir = safe_join_child(&canonical_root, name)?;
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "심볼릭 링크 디렉터리는 사용할 수 없습니다: {}",
                    dir.display()
                ));
            }
            if !meta.is_dir() {
                return Err(format!("디렉터리가 아닙니다: {}", dir.display()));
            }
            let canonical_dir = std::fs::canonicalize(&dir)
                .map_err(|e| format!("디렉터리 해석 실패 ({}): {e}", dir.display()))?;
            ensure_within(&canonical_root, &canonical_dir)?;
            if canonical_dir == canonical_root {
                return Err(format!("루트 자신은 자식 디렉터리가 아닙니다: {name}"));
            }
            Ok(canonical_dir)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&dir)
                .map_err(|e| format!("디렉터리 생성 실패 ({}): {e}", dir.display()))?;
            let canonical_dir = std::fs::canonicalize(&dir)
                .map_err(|e| format!("디렉터리 해석 실패 ({}): {e}", dir.display()))?;
            ensure_within(&canonical_root, &canonical_dir)?;
            Ok(canonical_dir)
        }
        Err(e) => Err(format!("경로 확인 실패 ({}): {e}", dir.display())),
    }
}

/// canonical 루트 아래 `target`이 존재하는 안전한 디렉터리면 canonical 경로를 반환한다.
/// 없으면 None, symlink/비디렉터리/루트 밖이면 오류.
pub fn resolve_existing_dir_under(
    canonical_root: &Path,
    target: &Path,
) -> Result<Option<PathBuf>, String> {
    match std::fs::symlink_metadata(target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("경로 확인 실패 ({}): {e}", target.display())),
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "심볼릭 링크 디렉터리는 사용할 수 없습니다: {}",
                    target.display()
                ));
            }
            if !meta.is_dir() {
                return Err(format!("디렉터리가 아닙니다: {}", target.display()));
            }
            let canonical = std::fs::canonicalize(target)
                .map_err(|e| format!("디렉터리 해석 실패 ({}): {e}", target.display()))?;
            ensure_within(canonical_root, &canonical)?;
            if canonical == canonical_root {
                return Err(format!(
                    "루트 자신은 삭제 대상이 아닙니다: {}",
                    target.display()
                ));
            }
            Ok(Some(canonical))
        }
    }
}

/// 루트의 단일 자식 이름으로 존재하는 안전한 디렉터리를 찾는다(없으면 None).
pub fn resolve_existing_child_dir(root: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    validate_single_component(name)?;
    match std::fs::symlink_metadata(root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("루트 경로 확인 실패 ({}): {e}", root.display())),
        Ok(_) => {}
    }
    let canonical_root = std::fs::canonicalize(root)
        .map_err(|e| format!("루트 경로 해석 실패 ({}): {e}", root.display()))?;
    resolve_existing_dir_under(&canonical_root, &canonical_root.join(name))
}

/// `base_canonical` 하위 상대 경로에서 기존 구성요소에 심볼릭 링크가 있으면 거부한다.
/// 아직 없는 구성요소는 통과하며, 최종 경로는 `safe_relative_join`으로 결합한다.
pub fn safe_relative_target_within(base_canonical: &Path, rel: &str) -> Result<PathBuf, String> {
    let target = safe_relative_join(base_canonical, rel)?;
    let rel_path = Path::new(rel);
    let mut cur = base_canonical.to_path_buf();
    for comp in rel_path.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            match std::fs::symlink_metadata(&cur) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(format!(
                        "심볼릭 링크 경로는 사용할 수 없습니다: {}",
                        cur.display()
                    ));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("경로 확인 실패 ({}): {e}", cur.display())),
            }
        }
    }
    Ok(target)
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
        assert!(validate_single_component("CON").is_err());
        assert!(validate_single_component("NUL.txt").is_err());
        assert!(validate_single_component("COM1.log").is_err());
        assert!(validate_single_component("file.").is_err());
        assert!(validate_single_component("file ").is_err());
        assert!(validate_single_component("a\u{0007}b").is_err());
        assert!(validate_single_component("Qwen--Qwen3-8B").is_ok());
        assert!(validate_single_component("normal.txt").is_ok());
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
        assert!(safe_relative_join(base, "CON").is_err());
        assert!(safe_relative_join(base, "dir/NUL.txt").is_err());
        assert!(safe_relative_join(base, "a\u{0007}b").is_err());
        assert!(safe_relative_join(base, "a./b").is_err());
        assert!(safe_relative_join(base, "a/b.txt").is_ok());
    }

    #[test]
    fn resolve_existing_child_dir_는_안전한_디렉터리만_반환한다() {
        let root = temp_dir("resolve_child");
        std::fs::create_dir(root.join("safe")).unwrap();
        let found = resolve_existing_child_dir(&root, "safe").unwrap().unwrap();
        assert_eq!(found, std::fs::canonicalize(root.join("safe")).unwrap());
        assert!(resolve_existing_child_dir(&root, "missing")
            .unwrap()
            .is_none());

        std::fs::write(root.join("file"), "x").unwrap();
        assert!(resolve_existing_child_dir(&root, "file").is_err());
        assert!(resolve_existing_child_dir(&root, "../escape").is_err());

        let outside = temp_dir("resolve_outside");
        assert!(resolve_existing_dir_under(&root, &outside).is_err());
        assert!(resolve_existing_dir_under(&root, &root).is_err());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn has_sensitive_path_component_는_민감_디렉터리와_파일을_잡는다() {
        assert!(has_sensitive_path_component(Path::new(
            "/home/u/.ssh/id_rsa"
        )));
        assert!(has_sensitive_path_component(Path::new(
            "/home/u/project/.aws/config"
        )));
        assert!(has_sensitive_path_component(Path::new(
            "C:/Users/u/.kube/config"
        )));
        assert!(has_sensitive_path_component(Path::new(
            "/home/u/project/.env"
        )));
        assert!(!has_sensitive_path_component(Path::new(
            "/home/u/project/src/main.rs"
        )));
        assert!(is_sensitive_dir(".DOCKER"));
    }

    #[test]
    fn prepare_child_dir_는_디렉터리를_생성하고_파일을_거부한다() {
        let dir = temp_dir("prepare_child");
        let child = prepare_child_dir(&dir, "org--repo").unwrap();
        assert!(child.is_dir());
        assert_eq!(child, std::fs::canonicalize(dir.join("org--repo")).unwrap());
        std::fs::write(dir.join("not_a_dir"), "x").unwrap();
        assert!(prepare_child_dir(&dir, "not_a_dir").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn prepare_child_dir와_safe_relative_target은_symlink_탈출을_거부한다() {
        let root = temp_dir("symlink_root");
        let outside = temp_dir("symlink_out");
        std::os::unix::fs::symlink(&outside, root.join("linked")).unwrap();
        assert!(prepare_child_dir(&root, "linked").is_err());

        let repo = root.join("repo");
        std::fs::create_dir(&repo).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("sub")).unwrap();
        let base = std::fs::canonicalize(&repo).unwrap();
        assert!(safe_relative_target_within(&base, "sub/file.bin").is_err());
        assert!(safe_relative_target_within(&base, "new/file.bin").is_ok());
        assert!(resolve_existing_child_dir(&root, "linked").is_err());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn sensitive_file_판정() {
        assert!(is_sensitive_file("id_rsa"));
        assert!(is_sensitive_file("id_ed25519_sk"));
        assert!(is_sensitive_file(".env"));
        assert!(is_sensitive_file(".env.local"));
        assert!(is_sensitive_file(".envrc"));
        assert!(is_sensitive_file(".git-credentials"));
        assert!(is_sensitive_file("credentials.yaml"));
        assert!(is_sensitive_file(".pypirc"));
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
