use crate::commands::recall_backend;
use crate::fs_atomic;
use crate::platform;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::sync::Mutex;

/// read-modify-write 직렬화 — `add_to_memory`와 RAG 인덱싱이 동시에 실행될 때
/// 나중 저장이 앞선 변경을 덮어쓰는 lost update를 막는다.
static MEMORY_LOCK: Mutex<()> = Mutex::new(());

pub fn store_lock() -> std::sync::MutexGuard<'static, ()> {
    MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MemoryEntry {
    pub content: String,
    pub embedding: Vec<f32>,
    pub timestamp: u64,
    /// RAG 코드 청크의 소스 파일 rel_path. history/healing entry는 None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct SemanticMemory {
    pub entries: Vec<MemoryEntry>,
    /// rel_path → mtime_secs — 증분 인덱싱용 mtime 캐시.
    #[serde(default)]
    pub file_mtimes: HashMap<String, u64>,
}

impl SemanticMemory {
    pub fn load() -> Self {
        let path = platform::home_dir().join(".lum_memory.json");
        let Ok(data) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str(&data) {
            Ok(memory) => memory,
            Err(err) => {
                // 손상된 파일을 백업하고 다음 실행에서 복구할 수 있게 한다.
                let backup = path.with_extension("json.bak");
                let _ = fs::copy(&path, &backup);
                eprintln!("memory parse error: {err} (backup: {})", backup.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = platform::home_dir().join(".lum_memory.json");
        let data = serde_json::to_string(self).map_err(|e| e.to_string())?;
        fs_atomic::atomic_write_str(&path, &data).map_err(|e| e.to_string())
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na * nb)
}

#[tauri::command]
pub async fn add_to_memory(content: String, embedding: Vec<f32>) -> Result<(), String> {
    let _guard = store_lock();
    let mut memory = SemanticMemory::load();
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    memory.entries.push(MemoryEntry {
        content,
        embedding,
        timestamp,
        file: None,
    });

    // M9: 일반 채팅 메모리만 1000개 상한. RAG 코드 청크(`file: Some`)는
    // 여기서 지우면 file_mtimes가 남아 재인덱싱도 안 되므로 보존한다.
    if memory.entries.iter().filter(|e| e.file.is_none()).count() > 1000 {
        let mut remove_budget = memory
            .entries
            .iter()
            .filter(|e| e.file.is_none())
            .count()
            .saturating_sub(1000);
        memory.entries.retain(|e| {
            if remove_budget > 0 && e.file.is_none() {
                remove_budget -= 1;
                false
            } else {
                true
            }
        });
    }

    memory.save()
}

/// Phase 118 — recall에서 호출. timestamp(s) 일치하는 entry들 일괄 삭제.
pub fn forget_by_ts(timestamps: &[u64]) -> Result<usize, String> {
    let _guard = store_lock();
    let mut mem = SemanticMemory::load();
    let before = mem.entries.len();
    let target_set: std::collections::HashSet<u64> = timestamps.iter().copied().collect();
    mem.entries.retain(|e| !target_set.contains(&e.timestamp));
    let removed = before - mem.entries.len();
    if removed > 0 {
        mem.save()?;
    }
    Ok(removed)
}

/// Phase 118 — 지정 ts(초) 이전 entry 일괄 삭제.
pub fn forget_before(ts_s: u64) -> Result<usize, String> {
    let _guard = store_lock();
    let mut mem = SemanticMemory::load();
    let before = mem.entries.len();
    mem.entries.retain(|e| e.timestamp >= ts_s);
    let removed = before - mem.entries.len();
    if removed > 0 {
        mem.save()?;
    }
    Ok(removed)
}

#[tauri::command]
pub async fn search_memory(query_embedding: Vec<f32>, limit: usize) -> Result<Vec<String>, String> {
    let requested_backend = recall_backend::load_requested_backend_key();
    let vector_backend = recall_backend::resolve_backend(requested_backend.as_deref());
    let memory = SemanticMemory::load();
    let mut scored: Vec<(f32, String)> = memory
        .entries
        .iter()
        .map(|entry| {
            let score = vector_backend.similarity(&query_embedding, &entry.embedding);
            (score, entry.content.clone())
        })
        .filter(|(score, _)| *score > 0.7) // 유사도 임계값
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(scored
        .into_iter()
        .take(limit)
        .map(|(_, content)| content)
        .collect())
}
