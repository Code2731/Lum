use anyhow::{Result, bail};
use gpui_kit::component::dock::{DockAreaState, PanelInfo, PanelState};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const PANEL_NAMES: [&str; 4] = [
    "lum-terminal-a",
    "lum-terminal-b",
    "lum-ai",
    "lum-inspector",
];
pub const VERSION: usize = 1;

pub fn path() -> PathBuf {
    if std::env::args().any(|arg| arg == "--smoke-test") {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/smoke-layout.json");
    }
    std::env::var_os("LUM_GPUI_LAYOUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/workspace-layout.json")
        })
}

pub fn load(path: &Path) -> Result<DockAreaState> {
    let state: DockAreaState = serde_json::from_slice(&std::fs::read(path)?)?;
    validate(&state)?;
    Ok(state)
}

pub fn validate(state: &DockAreaState) -> Result<()> {
    if state.version != Some(VERSION) {
        bail!("배치 버전이 맞지 않습니다");
    }
    let mut names = BTreeSet::new();
    visit(&state.center, &mut names, 0)?;
    for dock in [&state.left_dock, &state.right_dock, &state.bottom_dock]
        .into_iter()
        .flatten()
    {
        visit(dock.panel(), &mut names, 0)?;
    }
    if names != PANEL_NAMES.into_iter().map(str::to_owned).collect() {
        bail!("저장된 배치에 필수 패널이 누락되어 있습니다");
    }
    Ok(())
}

fn visit(panel: &PanelState, names: &mut BTreeSet<String>, depth: usize) -> Result<()> {
    if depth > 32 {
        bail!("배치가 너무 깊게 중첩되어 있습니다");
    }
    if matches!(panel.info, PanelInfo::Panel(_)) {
        if !PANEL_NAMES.contains(&panel.panel_name.as_str())
            || !names.insert(panel.panel_name.clone())
        {
            bail!("알 수 없거나 중복된 패널: {}", panel.panel_name);
        }
    }
    for child in &panel.children {
        visit(child, names, depth + 1)?;
    }
    Ok(())
}

pub fn save(path: &Path, state: &DockAreaState) -> Result<()> {
    validate(state)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(state)?)?;
    std::fs::rename(&temporary, path)?;
    Ok(())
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
        state.version = Some(2);
        assert!(validate(&state).is_err());
    }

    #[test]
    fn saves_over_existing_layout_and_rejects_corrupt_file() {
        let path =
            std::env::temp_dir().join(format!("lum-gpui-layout-test-{}.json", std::process::id()));
        let state = valid_state();
        save(&path, &state).unwrap();
        save(&path, &state).unwrap();
        assert_eq!(load(&path).unwrap(), state);
        std::fs::write(&path, b"broken JSON").unwrap();
        assert!(load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
