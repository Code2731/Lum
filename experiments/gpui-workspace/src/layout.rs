use anyhow::{Result, bail};
use gpui_kit::component::dock::{DockAreaState, PanelInfo, PanelState};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_LAYOUT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_BACKUP_BYTES: u64 = 16 * 1024 * 1024;
static BACKUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub const PANEL_NAMES: [&str; 4] = [
    "lum-terminal-a",
    "lum-terminal-b",
    "lum-ai",
    "lum-inspector",
];
pub const VERSION: usize = 2;
pub const EXTRA_TERMINAL_NAME: &str = "lum-terminal-extra";
pub const MAX_EXTRA_TERMINALS: usize = 32;
pub const MAX_TERMINAL_ID: usize = 1_000_000;

pub fn path() -> PathBuf {
    if std::env::args().any(|arg| arg == "--smoke-test") {
        if std::env::args().any(|arg| arg == "--smoke-layout-recovery") {
            return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
                "target/smoke-layout-recovery-{}.json",
                std::process::id()
            ));
        }
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/smoke-layout.json");
    }
    std::env::var_os("LUM_GPUI_LAYOUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/workspace-layout.json")
        })
}

pub const SMOKE_INVALID_LAYOUT: &[u8] = b"invalid GPUI layout fixture";

pub fn verify_smoke_backup(path: &Path) -> Result<()> {
    let prefix = format!(
        "{}.invalid-",
        path.file_name()
            .ok_or_else(|| anyhow::anyhow!("시험 경로 오류"))?
            .to_string_lossy()
    );
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("시험 폴더 오류"))?;
    for entry in std::fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(&prefix)
            && std::fs::read(entry.path())? == SMOKE_INVALID_LAYOUT
        {
            return Ok(());
        }
    }
    bail!("손상된 시험 배치의 백업을 찾지 못했습니다")
}

pub fn load(path: &Path) -> Result<DockAreaState> {
    let file = std::fs::File::open(path)?;
    let mut data = Vec::new();
    file.take(MAX_LAYOUT_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_LAYOUT_BYTES {
        bail!("저장된 배치 파일이 너무 큽니다");
    }
    let mut state: DockAreaState = serde_json::from_slice(&data)?;
    validate(&state)?;
    if state.version == Some(1) { state.version = Some(VERSION); }
    Ok(state)
}

pub fn backup_invalid(path: &Path) -> Result<PathBuf> {
    let file = std::fs::File::open(path)?;
    let mut data = Vec::new();
    file.take(MAX_BACKUP_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BACKUP_BYTES {
        bail!("배치 파일이 너무 커서 자동 백업을 건너뜁니다");
    }
    let name = path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("배치 파일 이름이 없습니다"))?
        .to_string_lossy();
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    for _ in 0..100 {
        let sequence = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let backup = path.with_file_name(format!("{name}.invalid-{time}-{sequence}.bak"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&backup)
        {
            Ok(mut output) => {
                output.write_all(&data)?;
                output.sync_all()?;
                return Ok(backup);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    bail!("배치 백업 파일 이름을 만들 수 없습니다")
}

pub fn validate(state: &DockAreaState) -> Result<()> {
    if !matches!(state.version, Some(1) | Some(VERSION)) {
        bail!("배치 버전이 맞지 않습니다");
    }
    let mut names = BTreeSet::new();
    let mut extras = BTreeSet::new();
    visit(&state.center, &mut names, &mut extras, state.version == Some(1), 0)?;
    for dock in [&state.left_dock, &state.right_dock, &state.bottom_dock]
        .into_iter()
        .flatten()
    {
        visit(dock.panel(), &mut names, &mut extras, state.version == Some(1), 0)?;
    }
    if names != PANEL_NAMES.into_iter().map(str::to_owned).collect() {
        bail!("저장된 배치에 필수 패널이 누락되어 있습니다");
    }
    Ok(())
}

pub fn extra_terminal_id(info: &PanelInfo) -> Option<usize> {
    let PanelInfo::Panel(value) = info else { return None; };
    let id = usize::try_from(value.get("terminal_id")?.as_u64()?).ok()?;
    (2..=MAX_TERMINAL_ID).contains(&id).then_some(id)
}

pub fn extra_terminal_ids(state: &DockAreaState) -> Result<BTreeSet<usize>> {
    validate(state)?;
    fn collect(panel: &PanelState, result: &mut BTreeSet<usize>) {
        if panel.panel_name == EXTRA_TERMINAL_NAME {
            if let Some(id) = extra_terminal_id(&panel.info) { result.insert(id); }
        }
        for child in &panel.children { collect(child, result); }
    }
    let mut result = BTreeSet::new();
    collect(&state.center, &mut result);
    for dock in [&state.left_dock, &state.right_dock, &state.bottom_dock].into_iter().flatten() { collect(dock.panel(), &mut result); }
    Ok(result)
}

fn visit(panel: &PanelState, names: &mut BTreeSet<String>, extras: &mut BTreeSet<usize>, legacy: bool, depth: usize) -> Result<()> {
    if depth > 32 {
        bail!("배치가 너무 깊게 중첩되어 있습니다");
    }
    if matches!(panel.info, PanelInfo::Panel(_)) {
        if panel.panel_name == EXTRA_TERMINAL_NAME {
            let id = extra_terminal_id(&panel.info).ok_or_else(|| anyhow::anyhow!("추가 터미널 식별자가 올바르지 않습니다"))?;
            if legacy || !extras.insert(id) || extras.len() > MAX_EXTRA_TERMINALS { bail!("추가 터미널이 중복되었거나 한도를 초과했습니다"); }
        } else if !PANEL_NAMES.contains(&panel.panel_name.as_str()) || !names.insert(panel.panel_name.clone()) {
            bail!("알 수 없거나 중복된 패널: {}", panel.panel_name);
        }
        if !panel.children.is_empty() { bail!("패널에 잘못된 하위 항목이 있습니다"); }
    }
    for child in &panel.children {
        visit(child, names, extras, legacy, depth + 1)?;
    }
    Ok(())
}

pub fn save(path: &Path, state: &DockAreaState) -> Result<()> {
    validate(state)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_vec_pretty(state)?;
    let name = path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("배치 파일 이름이 없습니다"))?
        .to_string_lossy();
    for _ in 0..100 {
        let sequence = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary =
            path.with_file_name(format!(".{name}.tmp-{}-{sequence}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(mut file) => {
                let result = (|| -> Result<()> {
                    file.write_all(&data)?;
                    file.sync_all()?;
                    drop(file);
                    std::fs::rename(&temporary, path)?;
                    Ok(())
                })();
                if result.is_err() {
                    let _ = std::fs::remove_file(&temporary);
                }
                return result;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    bail!("배치 저장 임시 파일을 만들 수 없습니다")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_state() -> DockAreaState {
        DockAreaState {
            version: Some(VERSION),
            center: PanelState {
                panel_name: "tabs".into(),
                children: PANEL_NAMES
                    .iter()
                    .map(|name| PanelState::new(*name))
                    .collect(),
                info: PanelInfo::tabs(0),
            },
            ..Default::default()
        }
    }

    #[test]
    fn restores_schema_and_rejects_missing_duplicate_and_unknown_panels() {
        let initial = valid_state();
        let decoded = serde_json::from_str(&serde_json::to_string(&initial).unwrap()).unwrap();
        assert!(validate(&decoded).is_ok());
        let mut state = initial.clone();
        state.center.children.pop();
        assert!(validate(&state).is_err());
        state = initial.clone();
        state.center.children[0] = state.center.children[1].clone();
        assert!(validate(&state).is_err());
        state = initial.clone();
        state.center.children[0].panel_name = "unknown".into();
        assert!(validate(&state).is_err());
        state = initial;
        state.version = Some(VERSION + 1);
        assert!(validate(&state).is_err());
    }

    #[test]
    fn extra_terminal_ids_are_unique_bounded_and_rejected_in_legacy_layouts() {
        let mut state = valid_state();
        let extra = |id| PanelState { panel_name: EXTRA_TERMINAL_NAME.into(), children: Vec::new(), info: PanelInfo::panel(serde_json::json!({"terminal_id": id})) };
        state.center.children.push(extra(2));
        state.center.children.push(extra(9));
        assert_eq!(extra_terminal_ids(&state).unwrap(), BTreeSet::from([2, 9]));
        let mut duplicate = state.clone();
        duplicate.center.children.push(extra(2));
        assert!(validate(&duplicate).is_err());
        let mut invalid = state.clone();
        invalid.center.children.push(extra(1));
        assert!(validate(&invalid).is_err());
        let mut legacy = state.clone();
        legacy.version = Some(1);
        assert!(validate(&legacy).is_err());
        let mut old = valid_state();
        old.version = Some(1);
        assert!(validate(&old).is_ok());
    }

    #[test]
    fn saves_over_existing_layout_and_rejects_corrupt_file() {
        let path =
            std::env::temp_dir().join(format!("lum-gpui-layout-test-{}.json", std::process::id()));
        let state = valid_state();
        let previous_temporary = path.with_extension("json.tmp");
        std::fs::write(&previous_temporary, "기존 파일".as_bytes()).unwrap();
        save(&path, &state).unwrap();
        save(&path, &state).unwrap();
        assert_eq!(load(&path).unwrap(), state);
        std::fs::write(&path, b"broken JSON").unwrap();
        assert!(load(&path).is_err());
        assert_eq!(
            std::fs::read(&previous_temporary).unwrap(),
            "기존 파일".as_bytes()
        );
        std::fs::remove_file(previous_temporary).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn corrupt_layout_backup_preserves_original_and_never_overwrites_backup() {
        let path =
            std::env::temp_dir().join(format!("lum-broken-layout-{}.json", std::process::id()));
        std::fs::write(&path, b"invalid layout").unwrap();
        assert!(load(&path).is_err());
        let first = backup_invalid(&path).unwrap();
        let second = backup_invalid(&path).unwrap();
        assert_ne!(first, second);
        for file in [&path, &first, &second] {
            assert_eq!(std::fs::read(file).unwrap(), b"invalid layout");
        }
        std::fs::remove_file(first).unwrap();
        std::fs::remove_file(second).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn oversized_layout_is_not_loaded_or_backed_up() {
        let path =
            std::env::temp_dir().join(format!("lum-large-layout-{}.json", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_BACKUP_BYTES + 1).unwrap();
        assert!(load(&path).is_err());
        assert!(backup_invalid(&path).is_err());
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            MAX_BACKUP_BYTES + 1
        );
        drop(file);
        std::fs::remove_file(path).unwrap();
    }
}
