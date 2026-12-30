// Phase 116 — Worktree Squad.
// `/squad new <task>` 또는 SquadPanel에서 새 squad를 만들면 git worktree를 생성하고
// 그 디렉터리에서 ReAct 에이전트(또는 사용자 손)로 task 진행. 메인 워킹트리는 안 건드림.
//
// 영속: ~/.lum_squads.json — Vec<Squad>. mistralrs는 단일 인스턴스를 공유(Mutex 직렬화) —
// VRAM 한계상 N개 모델 동시 로드는 향후 페이즈로.

use crate::platform;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

/// squad 저장소 read-modify-write 직렬화 — 동시 생성/삭제 시 lost update 방지.
static SQUAD_STORE_LOCK: Mutex<()> = Mutex::new(());

fn store_lock() -> MutexGuard<'static, ()> {
    SQUAD_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn squads_path() -> PathBuf {
    platform::home_dir().join(".lum_squads.json")
}

fn squads_dir() -> PathBuf {
    platform::home_dir().join(".lum_squads")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Squad {
    pub id: String,            // <slug>-<timestamp>
    pub task: String,          // 사용자가 입력한 원문
    pub worktree_path: String, // ~/.lum_squads/<id>
    pub branch: String,        // lum-squad/<id>
    pub base_branch: String,   // 분기점 브랜치 (예: "main")
    pub repo_root: String,     // 부모 repo 절대경로
    pub created_at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Store {
    squads: Vec<Squad>,
}

fn load_store() -> Store {
    crate::fs_atomic::read_text_limited(&squads_path(), 1024 * 1024)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_store(store: &Store) -> Result<(), String> {
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    crate::fs_atomic::atomic_write_str(&squads_path(), &json).map_err(|e| e.to_string())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 작업 설명을 슬러그로 변환 — 영문/숫자/공백/하이픈만 허용, 공백을 - 로, 최대 4단어.
fn validate_branch_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() || n.starts_with('-') || n == "." || n == ".." || n.contains("..") {
        return Err(format!("잘못된 브랜치명: {name}"));
    }
    if n.chars()
        .any(|c| c.is_whitespace() || matches!(c, '\\' | ':' | '?' | '*' | '[' | '\0'))
    {
        return Err(format!("잘못된 브랜치명: {name}"));
    }
    Ok(())
}

fn slugify(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == ' ' {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().take(4).collect();
    let slug = words.join("-");
    if slug.is_empty() {
        "squad".to_string()
    } else {
        slug
    }
}

fn run_git(args: &[&str], cwd: &std::path::Path) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(cwd);
    let out = crate::process_io::output_capped(&mut cmd, 1024 * 1024, 64 * 1024)
        .map_err(|e| format!("git 실행 실패: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("git {} 실패: {}", args.join(" "), stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// 한 번의 git rev-parse로 repo root + 현재 브랜치를 동시에 조회.
fn detect_repo_root_and_branch(cwd: &str) -> Result<(PathBuf, String), String> {
    let cwd_path = if cwd.trim().is_empty() {
        platform::home_dir()
    } else {
        PathBuf::from(cwd)
    };
    let out = run_git(
        &["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"],
        &cwd_path,
    )?;
    let mut lines = out.lines();
    let root = lines
        .next()
        .ok_or_else(|| "git rev-parse 결과가 비었습니다".to_string())?;
    let branch = lines
        .next()
        .ok_or_else(|| "현재 브랜치를 알 수 없습니다".to_string())?;
    Ok((PathBuf::from(root), branch.to_string()))
}

#[tauri::command]
pub fn squad_list() -> Result<Vec<Squad>, String> {
    Ok(load_store().squads)
}

/// 새 squad 생성. cwd 위치의 repo root를 찾고 git worktree add로 격리 디렉터리 생성.
/// base_branch가 None이면 현재 브랜치 사용.
#[tauri::command]
pub fn squad_create(
    task: String,
    cwd: String,
    base_branch: Option<String>,
) -> Result<Squad, String> {
    let task_trimmed = task.trim();
    if task_trimmed.is_empty() {
        return Err("task 설명이 비어있습니다".to_string());
    }

    let (repo, current_branch) = detect_repo_root_and_branch(&cwd)?;
    let base = match base_branch {
        Some(b) if !b.trim().is_empty() => b.trim().to_string(),
        _ => current_branch,
    };
    validate_branch_name(&base)?;

    let now = unix_now();
    let slug = slugify(task_trimmed);
    let id = format!("{}-{}", slug, now);
    let branch = format!("lum-squad/{}", id);
    validate_branch_name(&branch)?;

    crate::fs_atomic::ensure_private_dir(&squads_dir())
        .map_err(|e| format!("squads 디렉터리 생성 실패: {e}"))?;
    let worktree_path = squads_dir().join(&id);
    if worktree_path.exists() {
        return Err(format!(
            "worktree 경로가 이미 존재합니다: {}",
            worktree_path.display()
        ));
    }

    let wt_str = worktree_path.to_string_lossy().to_string();
    // `--`로 옵션 주입을 종료 — base가 `--force` 같은 값이어도 commit-ish로만 해석된다.
    run_git(
        &["worktree", "add", &wt_str, "-b", &branch, "--", &base],
        &repo,
    )
    .map_err(|e| format!("worktree 생성 실패: {e}"))?;

    let squad = Squad {
        id: id.clone(),
        task: task_trimmed.to_string(),
        worktree_path: wt_str,
        branch,
        base_branch: base,
        repo_root: repo.to_string_lossy().to_string(),
        created_at: now,
    };

    let _guard = store_lock();
    let mut store = load_store();
    store.squads.push(squad.clone());
    save_store(&store)?;
    Ok(squad)
}

/// squad 제거 — git worktree remove + 브랜치 삭제. 변경사항은 잃을 수 있으므로 force.
#[tauri::command]
pub fn squad_remove(id: String) -> Result<(), String> {
    let _guard = store_lock();
    let mut store = load_store();
    let idx = store
        .squads
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| format!("squad를 찾을 수 없습니다: {}", id))?;
    let squad = store.squads.remove(idx);

    let repo = PathBuf::from(&squad.repo_root);
    // 저장된 worktree 경로가 squads 루트 밖/심볼릭 링크면 삭제하지 않는다.
    let squads_root = squads_dir();
    let safe_worktree = if squads_root.exists() {
        let canonical_root = std::fs::canonicalize(&squads_root)
            .map_err(|e| format!("squads 루트 해석 실패: {e}"))?;
        crate::path_guard::resolve_existing_dir_under(
            &canonical_root,
            &PathBuf::from(&squad.worktree_path),
        )?
    } else {
        None
    };

    if let Some(worktree) = &safe_worktree {
        // worktree remove 실패는 경고만 — 디렉터리가 이미 사라졌을 수 있음.
        let wt_arg = worktree.to_string_lossy().to_string();
        let _ = run_git(&["worktree", "remove", "--force", &wt_arg], &repo);
    }
    // 브랜치 삭제 — 다른 worktree에서 체크아웃 중이면 실패할 수 있음.
    if validate_branch_name(&squad.branch).is_ok() {
        let _ = run_git(&["branch", "-D", &squad.branch], &repo);
    }
    // 검증된 worktree 디렉터리만 정리.
    if let Some(worktree) = safe_worktree {
        let _ = std::fs::remove_dir_all(worktree);
    }

    save_store(&store)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_name_검증() {
        assert!(validate_branch_name("main").is_ok());
        assert!(validate_branch_name("lum-squad/fix-123").is_ok());
        assert!(validate_branch_name("--force").is_err());
        assert!(validate_branch_name("a b").is_err());
        assert!(validate_branch_name("a..b").is_err());
        assert!(validate_branch_name("").is_err());
    }

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Fix login bug"), "fix-login-bug");
    }

    #[test]
    fn slugify_truncates_to_four_words() {
        assert_eq!(slugify("a b c d e f"), "a-b-c-d");
    }

    #[test]
    fn slugify_drops_non_alphanumeric() {
        assert_eq!(
            slugify("feat: Phase 116!! 🚀 squad"),
            "feat-phase-116-squad"
        );
    }

    #[test]
    fn slugify_empty_returns_squad() {
        assert_eq!(slugify("   "), "squad");
        assert_eq!(slugify("!!!"), "squad");
    }

    #[test]
    fn slugify_preserves_korean_alphanumerics() {
        // is_alphanumeric은 유니코드 알파벳을 허용 — 한글도 슬러그에 살아남는다.
        // 회귀 가드: 향후 ascii-only로 바꾸면 이 케이스도 같이 변경.
        let s = slugify("로그인 버그 수정");
        assert!(!s.is_empty());
        assert!(s.contains("로그인"));
    }
}
