use serde::Deserialize;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 20;

#[derive(Deserialize)]
struct Store {
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    exit_code: i32,
}

impl Entry {
    pub fn preview(&self) -> String {
        let mut chars = self.command.chars();
        let command: String = chars
            .by_ref()
            .take(256)
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect();
        let suffix = if chars.next().is_some() { "…" } else { "" };
        format!("종료 {} · {}{}", self.exit_code, command, suffix)
    }
}

pub fn recent(path: &Path) -> Result<Vec<Entry>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("명령 기록을 읽을 수 없습니다: {error}")),
    };
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|error| format!("명령 기록을 읽을 수 없습니다: {error}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("명령 기록 파일이 16 MiB를 초과합니다".into());
    }
    let store: Store = serde_json::from_slice(&data)
        .map_err(|error| format!("명령 기록 형식이 올바르지 않습니다: {error}"))?;
    Ok(store.entries.into_iter().rev().take(MAX_ENTRIES).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_recent_entries_without_changing_file() {
        let path =
            std::env::temp_dir().join(format!("lum-history-test-{}.json", std::process::id()));
        let data = r#"{"entries":[{"command":"첫 명령","exit_code":0,"embedding":[0.1]},{"command":"다음\n명령","exit_code":2}]}"#;
        std::fs::write(&path, data).unwrap();
        let entries = recent(&path).unwrap();
        assert_eq!(
            entries.iter().map(Entry::preview).collect::<Vec<_>>(),
            ["종료 2 · 다음 명령", "종료 0 · 첫 명령"]
        );
        assert_eq!(entries[0].command, "다음\n명령");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), data);
        std::fs::write(&path, "{").unwrap();
        assert!(recent(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(recent(&path).unwrap().is_empty());
    }
}
