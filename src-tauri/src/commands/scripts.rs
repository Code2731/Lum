use crate::fs_atomic;
use crate::platform;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// script 저장소 read-modify-write 직렬화 — 동시 저장/삭제 시 lost update 방지.
static SCRIPT_STORE_LOCK: Mutex<()> = Mutex::new(());

fn store_lock() -> MutexGuard<'static, ()> {
    SCRIPT_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn scripts_path() -> PathBuf {
    platform::home_dir().join(".lum_scripts.json")
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Script {
    pub id: String,
    pub name: String,
    pub description: String,
    pub commands: Vec<String>,
    pub created_at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct ScriptStore {
    scripts: Vec<Script>,
}

fn load_store() -> ScriptStore {
    let path = scripts_path();
    crate::fs_atomic::read_text_limited(&path, 4 * 1024 * 1024)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_store(store: &ScriptStore) -> Result<(), String> {
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs_atomic::atomic_write_str(&scripts_path(), &json).map_err(|e| e.to_string())
}

fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn list_scripts() -> Result<Vec<Script>, String> {
    Ok(load_store().scripts)
}

#[tauri::command]
pub fn save_script(
    name: String,
    description: String,
    commands: Vec<String>,
) -> Result<Script, String> {
    let _guard = store_lock();
    let now = unix_now_ms();
    let mut store = load_store();
    let script = Script {
        id: format!("sc-{now}"),
        name,
        description,
        commands,
        created_at: now,
    };
    store.scripts.push(script.clone());
    save_store(&store)?;
    Ok(script)
}

#[tauri::command]
pub fn delete_script(id: String) -> Result<(), String> {
    let _guard = store_lock();
    let mut store = load_store();
    store.scripts.retain(|s| s.id != id);
    save_store(&store)
}
