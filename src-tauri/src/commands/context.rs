use std::path::{Path, PathBuf};

const MAX_READ_TEXT_FILE_BYTES: usize = 1_200_000;
/// 컨텍스트 수집 시 파일 전체를 읽는 상한 — `truncate`는 읽은 뒤 자르므로 OOM 방지용.
const MAX_CONTEXT_FILE_BYTES: u64 = 2 * 1024 * 1024;

const MAX_CTX_CHARS: usize = 40_000;
const FILE_CHUNK: usize = 8_000;
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    ".next",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    "vendor",
    ".cache",
    "coverage",
];
const TEXT_EXTS: &[&str] = &[
    "rs",
    "ts",
    "tsx",
    "js",
    "jsx",
    "mjs",
    "py",
    "go",
    "toml",
    "json",
    "md",
    "txt",
    "yaml",
    "yml",
    "sh",
    "css",
    "scss",
    "html",
    "sql",
    "c",
    "cpp",
    "h",
    "java",
    "rb",
    "swift",
    "kt",
    "env",
    "gitignore",
    "dockerfile",
];

/// 디렉토리 스캔 상한 — 거대한 트리/무한 순환에서 메모리·시간 소진 방지.
const MAX_CONTEXT_DIR_ENTRIES: usize = 5000;
const MAX_CONTEXT_DIR_DEPTH: usize = 32;

/// 파일 하나를 buf에 추가
fn append_file(path: &Path, buf: &mut String, total: &mut usize) {
    if *total >= MAX_CTX_CHARS {
        return;
    }
    if std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return;
    }
    // .env·credentials·키 파일 같은 민감 파일은 AI 컨텍스트(클라우드 전송 포함)에서 제외.
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if crate::path_guard::is_sensitive_file(name) {
            return;
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !TEXT_EXTS.contains(&ext.as_str()) && !ext.is_empty() {
        return;
    }
    let Ok(meta) = std::fs::metadata(path) else {
        return;
    };
    if meta.len() > MAX_CONTEXT_FILE_BYTES {
        return;
    }
    let Ok(content) = crate::fs_atomic::read_text_limited(path, MAX_CONTEXT_FILE_BYTES) else {
        return;
    };
    let header = format!("\n### {}\n```{}\n", path.display(), ext);
    let footer = "\n```\n";
    let available = MAX_CTX_CHARS.saturating_sub(*total + header.len() + footer.len());
    let snippet: String = content.chars().take(available.min(FILE_CHUNK)).collect();
    let truncated = snippet.chars().count() < content.chars().count();
    buf.push_str(&header);
    buf.push_str(&snippet);
    if truncated {
        buf.push_str("\n... (truncated)");
    }
    buf.push_str(footer);
    *total += header.len() + snippet.len() + footer.len();
}

/// 디렉토리를 재귀 탐색하며 buf에 추가
fn append_dir(dir: &Path, buf: &mut String, total: &mut usize) {
    append_dir_inner(dir, buf, total, 0);
}

fn append_dir_inner(dir: &Path, buf: &mut String, total: &mut usize, depth: usize) {
    if *total >= MAX_CTX_CHARS || depth > MAX_CONTEXT_DIR_DEPTH {
        return;
    }
    if std::fs::symlink_metadata(dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return;
    }
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if SKIP_DIRS.contains(&name) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    // 상한+1개만 지연 수집해 거대한 디렉토리에서도 전체 엔트리를 Vec에 올리지 않는다.
    let mut entries: Vec<_> = entries
        .flatten()
        .filter(|e| {
            !e.file_name()
                .to_str()
                .map(|s| s.starts_with('.'))
                .unwrap_or(false)
        })
        .take(MAX_CONTEXT_DIR_ENTRIES + 1)
        .collect();
    let truncated = entries.len() > MAX_CONTEXT_DIR_ENTRIES;
    if truncated {
        entries.truncate(MAX_CONTEXT_DIR_ENTRIES);
    }
    entries.sort_by_key(|e| (e.path().is_dir(), e.file_name()));
    for entry in entries {
        if *total >= MAX_CTX_CHARS {
            break;
        }
        let p = entry.path();
        if p.is_dir() {
            append_dir_inner(&p, buf, total, depth + 1);
        } else {
            append_file(&p, buf, total);
        }
    }
    if truncated && *total < MAX_CTX_CHARS {
        let notice = "\n... (디렉토리 항목 상한으로 일부 생략)\n";
        buf.push_str(notice);
        *total += notice.len();
    }
}

// ── Git 컨텍스트 ─────────────────────────────────────────────────

fn run_git(cwd: &str, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).current_dir(cwd);
    crate::process_io::output_capped(&mut cmd, 1024 * 1024, 64 * 1024)
        .map(|o| {
            if o.status.success() {
                String::from_utf8_lossy(&o.stdout).trim().to_string()
            } else {
                String::new()
            }
        })
        .unwrap_or_default()
}

/// git status / diff --stat / log 를 합쳐 AI 컨텍스트 문자열로 반환.
#[tauri::command]
pub fn get_git_context(cwd: String) -> String {
    let mut parts: Vec<String> = Vec::new();

    let status = run_git(&cwd, &["status", "--short", "--branch"]);
    if !status.is_empty() {
        parts.push(format!("$ git status\n{status}"));
    }

    let staged = run_git(&cwd, &["diff", "--cached", "--stat"]);
    if !staged.is_empty() {
        parts.push(format!("$ git diff --cached --stat\n{staged}"));
    }

    let unstaged = run_git(&cwd, &["diff", "--stat"]);
    if !unstaged.is_empty() {
        parts.push(format!("$ git diff --stat\n{unstaged}"));
    }

    let log = run_git(&cwd, &["log", "--oneline", "-7"]);
    if !log.is_empty() {
        parts.push(format!("$ git log --oneline -7\n{log}"));
    }

    parts.join("\n\n")
}

/// staged diff (없으면 unstaged diff) 반환. 커밋 메시지 생성용. 최대 8 KB.
#[tauri::command]
pub fn get_staged_diff(cwd: String) -> String {
    let diff = run_git(&cwd, &["diff", "--cached"]);
    let raw = if diff.is_empty() {
        run_git(&cwd, &["diff"])
    } else {
        diff
    };
    raw.chars().take(8_000).collect()
}

// ── 파일 읽기 ────────────────────────────────────────────────────

/// .md 중심 문서 미리보기용 원문 텍스트 조회.
/// 경로가 상대 경로면 현재 작업 디렉터리 기준으로 해석.
#[tauri::command]
pub fn read_text_file(path: String, cwd: Option<String>) -> Result<String, String> {
    let is_win_abs = path.len() >= 3
        && path.chars().nth(1) == Some(':')
        && matches!(path.chars().nth(2), Some('\\') | Some('/'));

    let resolved: PathBuf = if path.starts_with("~/") {
        dirs::home_dir()
            .map(|h| h.join(&path[2..]))
            .ok_or_else(|| "홈 디렉토리를 찾을 수 없음".to_string())?
    } else if path.starts_with('/') || is_win_abs {
        PathBuf::from(&path)
    } else {
        PathBuf::from(cwd.as_deref().unwrap_or(".")).join(&path)
    };

    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "md" && ext != "markdown" {
        return Err("지원하지 않는 파일 형식입니다. .md 파일만 미리봅니다.".to_string());
    }
    if let Ok(meta) = std::fs::symlink_metadata(&resolved) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "심볼릭 링크 파일은 미리보기할 수 없습니다: {}",
                resolved.display()
            ));
        }
    }
    if let Some(name) = resolved.file_name().and_then(|n| n.to_str()) {
        if crate::path_guard::is_sensitive_file(name) {
            return Err(format!("민감한 파일은 미리보기할 수 없습니다: {name}"));
        }
    }

    if !resolved.is_file() {
        return Err(format!("파일이 아닙니다: {}", resolved.display()));
    }

    let metadata =
        std::fs::metadata(&resolved).map_err(|e| format!("메타데이터 확인 실패: {e}"))?;
    if metadata.len() > MAX_READ_TEXT_FILE_BYTES as u64 {
        return Err(format!("파일이 너무 큽니다: {} bytes", metadata.len()));
    }

    crate::fs_atomic::read_text_limited(&resolved, MAX_READ_TEXT_FILE_BYTES as u64)
        .map_err(|e| format!("읽기 실패: {e}"))
}

/// 경로(파일 or 디렉토리)를 읽어 AI 컨텍스트 문자열로 반환.
/// path가 상대 경로이면 cwd 기준으로 해석.
#[tauri::command]
pub fn read_path_for_context(path: String, cwd: Option<String>) -> Result<String, String> {
    // Windows 절대 경로 감지: "C:\..." 또는 "H:/..." — 드라이브 레터 + 콜론
    let is_win_abs = path.len() >= 3
        && path.chars().nth(1) == Some(':')
        && matches!(path.chars().nth(2), Some('\\') | Some('/'));

    let resolved: PathBuf = if path.starts_with("~/") {
        dirs::home_dir()
            .map(|h| h.join(&path[2..]))
            .ok_or_else(|| "홈 디렉토리를 찾을 수 없음".to_string())?
    } else if path.starts_with('/') || is_win_abs {
        PathBuf::from(&path)
    } else {
        PathBuf::from(cwd.as_deref().unwrap_or(".")).join(&path)
    };

    if !resolved.exists() {
        return Err(format!("경로를 찾을 수 없습니다: {}", resolved.display()));
    }

    let mut buf = String::new();
    let mut total = 0usize;

    if resolved.is_file() {
        append_file(&resolved, &mut buf, &mut total);
    } else {
        buf.push_str(&format!("## 디렉토리: {}\n", resolved.display()));
        total += buf.len();
        append_dir(&resolved, &mut buf, &mut total);
    }

    if buf.trim().is_empty() {
        buf = format!(
            "{} — 읽을 수 있는 텍스트 파일이 없습니다.",
            resolved.display()
        );
    }

    Ok(buf)
}

#[tauri::command]
pub fn get_project_context(cwd: String) -> String {
    if cwd.is_empty() {
        return String::new();
    }
    let dir = Path::new(&cwd);
    let mut parts: Vec<String> = Vec::new();

    if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
        parts.push(format!("cwd: {name}"));
    }

    // 파일 읽기 시도로 프로젝트 타입 감지 — exists() 사전 체크 없이 I/O 결과로 판단
    if let Some(ctx) = read_node_context(dir) {
        parts.push(ctx);
    } else if let Some(ctx) = read_cargo_context(dir) {
        parts.push(ctx);
    } else if dir.join("go.mod").exists() {
        parts.push("Go project".to_string());
    } else if dir.join("pyproject.toml").exists() || dir.join("setup.py").exists() {
        parts.push("Python project".to_string());
    } else if dir.join("pom.xml").exists() || dir.join("build.gradle").exists() {
        parts.push("Java project".to_string());
    }

    if dir.join(".git").exists() {
        parts.push("git repo".to_string());
    }

    parts.join(", ")
}

fn read_node_context(dir: &Path) -> Option<String> {
    let content =
        crate::fs_atomic::read_text_limited(&dir.join("package.json"), 1024 * 1024).ok()?;
    let json = serde_json::from_str::<serde_json::Value>(&content).ok()?;
    let name = json["name"].as_str().unwrap_or("");
    let scripts: Vec<&str> = json["scripts"]
        .as_object()
        .map(|s| s.keys().map(|k| k.as_str()).take(6).collect())
        .unwrap_or_default();
    Some(if scripts.is_empty() {
        format!("Node.js project \"{name}\"")
    } else {
        format!(
            "Node.js project \"{name}\" (scripts: {})",
            scripts.join(", ")
        )
    })
}

// ── 파일 탐색기용 디렉토리 리스팅 ───────────────────────────────

#[derive(serde::Serialize)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// 지정 경로의 하위 항목 목록 반환 (파일 탐색기용).
/// 디렉토리 우선, 이름순 정렬. 숨김 파일/폴더(dot) 제외.
#[tauri::command]
pub fn list_directory(path: String) -> Result<Vec<DirEntry>, String> {
    let resolved: PathBuf = if path.is_empty() || path == "~" {
        dirs::home_dir().ok_or_else(|| "홈 디렉토리 없음".to_string())?
    } else if path.starts_with("~/") {
        dirs::home_dir()
            .map(|h| h.join(&path[2..]))
            .ok_or_else(|| "홈 디렉토리 없음".to_string())?
    } else {
        PathBuf::from(&path)
    };

    if !resolved.exists() {
        return Err(format!("경로 없음: {}", resolved.display()));
    }
    if !resolved.is_dir() {
        return Err(format!("디렉토리 아님: {}", resolved.display()));
    }

    let mut entries: Vec<DirEntry> = std::fs::read_dir(&resolved)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let meta = e.metadata().ok()?;
            Some(DirEntry {
                name,
                path: e.path().to_string_lossy().into_owned(),
                is_dir: meta.is_dir(),
                size: if meta.is_file() { meta.len() } else { 0 },
            })
        })
        .collect();

    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });

    Ok(entries)
}

/// 상위 디렉토리 경로 반환 (파일 탐색기 "위로" 버튼용)
#[tauri::command]
pub fn parent_directory(path: String) -> Option<String> {
    PathBuf::from(&path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
}

fn read_cargo_context(dir: &Path) -> Option<String> {
    let content = crate::fs_atomic::read_text_limited(&dir.join("Cargo.toml"), 1024 * 1024).ok()?;
    let name = content
        .lines()
        .find(|l| l.trim_start().starts_with("name"))
        .and_then(|l| l.split('"').nth(1))
        .unwrap_or("unknown");
    Some(format!("Rust project \"{name}\""))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::*;
    #[cfg(unix)]
    use std::sync::atomic::{AtomicU64, Ordering};

    #[cfg(unix)]
    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    #[cfg(unix)]
    struct TempDir {
        path: PathBuf,
    }

    #[cfg(unix)]
    impl TempDir {
        fn new(label: &str) -> Self {
            let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "lum_context_{label}_{}_{}_{}",
                std::process::id(),
                nonce,
                id
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    #[cfg(unix)]
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn read_text_file은_민감파일과_symlink를_거부한다() {
        use super::read_text_file;
        let root = std::env::temp_dir().join(format!(
            "lum_read_text_guard_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".env.md"), "SECRET=leaked").unwrap();
        let err = read_text_file(
            root.join(".env.md").to_string_lossy().to_string(),
            Some(root.to_string_lossy().to_string()),
        )
        .unwrap_err();
        assert!(err.contains("민감"), "{err}");

        let ok_path = root.join("guide.md");
        std::fs::write(&ok_path, "# hello").unwrap();
        assert_eq!(
            read_text_file(
                ok_path.to_string_lossy().to_string(),
                Some(root.to_string_lossy().to_string()),
            )
            .unwrap(),
            "# hello"
        );

        #[cfg(unix)]
        {
            let link = root.join("link.md");
            std::os::unix::fs::symlink(&ok_path, &link).unwrap();
            assert!(read_text_file(
                link.to_string_lossy().to_string(),
                Some(root.to_string_lossy().to_string()),
            )
            .is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_path_for_context_는_민감_파일을_컨텍스트에서_제외한다() {
        use super::read_path_for_context;
        let root = std::env::temp_dir().join(format!(
            "lum_context_sensitive_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("visible.rs"), "fn visible() {}").unwrap();
        std::fs::write(root.join("credentials.json"), "{\"token\":\"leaked\"}").unwrap();
        std::fs::write(root.join(".env"), "SECRET=leaked").unwrap();

        let dir_out = read_path_for_context(
            root.to_string_lossy().to_string(),
            Some(root.to_string_lossy().to_string()),
        )
        .unwrap();
        assert!(dir_out.contains("fn visible()"), "{dir_out}");
        assert!(!dir_out.contains("leaked"), "{dir_out}");

        let file_out = read_path_for_context(
            root.join(".env").to_string_lossy().to_string(),
            Some(root.to_string_lossy().to_string()),
        )
        .unwrap();
        assert!(!file_out.contains("SECRET=leaked"), "{file_out}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn read_path_for_context_프로젝트_밖_symlink는_따라가지_않음() {
        let project = TempDir::new("project");
        let outside = TempDir::new("outside");
        std::fs::write(project.path().join("inside.rs"), "fn visible() {}").unwrap();
        std::fs::write(outside.path().join("secret.rs"), "fn leaked_secret() {}").unwrap();
        std::os::unix::fs::symlink(outside.path(), project.path().join("linked_dir")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.rs"),
            project.path().join("linked_file.rs"),
        )
        .unwrap();

        let out = read_path_for_context(
            project.path().to_string_lossy().to_string(),
            Some(project.path().to_string_lossy().to_string()),
        )
        .unwrap();

        assert!(out.contains("fn visible()"));
        assert!(!out.contains("leaked_secret"), "{out}");
    }
}
