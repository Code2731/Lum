use crate::fs_atomic;
use crate::platform;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// workspace 저장소 read-modify-write 직렬화 — 동시 저장/삭제 시 lost update 방지.
static WORKSPACE_STORE_LOCK: Mutex<()> = Mutex::new(());

fn store_lock() -> MutexGuard<'static, ()> {
    WORKSPACE_STORE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn workspace_path() -> PathBuf {
    platform::home_dir().join(".lum_workspaces.json")
}

fn backup_corrupt_workspace(path: &PathBuf, err: &str) {
    if !path.exists() {
        return;
    }

    let mut backup = path.with_extension("json.bak");
    if backup.exists() {
        let mut i = 1_u32;
        while backup.exists() {
            backup = path.with_extension(format!("json.bak.{i}"));
            i += 1;
        }
    }

    if std::fs::copy(path, &backup).is_ok() {
        eprintln!(
            "workspace parse error: {err} (backup: {})",
            backup.display()
        );
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct WorkspaceTab {
    pub id: String,
    pub title: String,
    pub cwd: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_cwd: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub tabs: Vec<WorkspaceTab>,
    pub active_tab_id: String,
    pub created_at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct WorkspaceStore {
    workspaces: Vec<Workspace>,
}

fn load_store() -> WorkspaceStore {
    let path = workspace_path();
    match crate::fs_atomic::read_text_limited(&path, 8 * 1024 * 1024) {
        Ok(s) => match serde_json::from_str(&s) {
            Ok(store) => store,
            Err(err) => {
                backup_corrupt_workspace(&path, &err.to_string());
                WorkspaceStore::default()
            }
        },
        Err(_) => WorkspaceStore::default(),
    }
}

fn save_store(store: &WorkspaceStore) -> Result<(), String> {
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs_atomic::atomic_write_str(&workspace_path(), &json).map_err(|e| e.to_string())
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[tauri::command]
pub fn save_workspace(
    name: String,
    tabs: Vec<WorkspaceTab>,
    active_tab_id: String,
) -> Result<Workspace, String> {
    let _guard = store_lock();
    let now = unix_now();
    let mut store = load_store();
    let ws = Workspace {
        id: format!("ws-{}", now),
        name,
        tabs,
        active_tab_id,
        created_at: now,
    };
    store.workspaces.push(ws.clone());
    save_store(&store)?;
    Ok(ws)
}

#[tauri::command]
pub fn list_workspaces() -> Result<Vec<Workspace>, String> {
    Ok(load_store().workspaces)
}

#[tauri::command]
pub fn delete_workspace(id: String) -> Result<(), String> {
    let _guard = store_lock();
    let mut store = load_store();
    store.workspaces.retain(|w| w.id != id);
    save_store(&store)
}
