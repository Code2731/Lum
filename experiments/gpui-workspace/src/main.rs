mod ai;
mod blocks;
mod history;
mod ime;
mod layout;
mod model_config;
mod mouse;
mod panel;
mod protocol;
mod pty;
mod terminal;

use gpui_kit::component::{
    ActiveTheme, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    dock::{
        DockArea, DockAreaState, DockEvent, DockLayout, DockSkin, panel_handle, register_panel,
    },
};
use gpui_kit::*;
use panel::{LabPanel, Metrics};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Workspace {
    area: Entity<DockArea>,
    panels: Vec<Entity<LabPanel>>,
    path: PathBuf,
    status: String,
    saving_allowed: bool,
    _subscriptions: Vec<Subscription>,
    save_task: Option<Task<()>>,
    _smoke_task: Option<Task<()>>,
}

impl Workspace {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (area, _) =
            DockSkin::dock_area("lum-gpui-workspace", Some(layout::VERSION), window, cx);
        let metrics = Arc::new(Mutex::new(Metrics::default()));
        let panels: Vec<_> = (0..4)
            .map(|index| cx.new(|cx| LabPanel::new(index, metrics.clone(), window, cx)))
            .collect();
        for (index, panel) in panels.iter().enumerate() {
            let panel = panel.clone();
            // 복원 시 이미 생성한 패널을 재사용해 PTY 중복 생성을 막는다.
            register_panel(cx, layout::PANEL_NAMES[index], move |_, _, _| {
                panel_handle(panel.clone())
            });
        }
        let path = layout::path();
        // 실패한 이전 시험의 배치를 다음 시험의 초기 상태로 사용하지 않는다.
        let has_saved_layout = (!std::env::args().any(|arg| arg == "--smoke-test")
            || std::env::args().any(|arg| arg == "--smoke-layout-recovery"))
            && path.try_exists().unwrap_or(true);
        let restored = if has_saved_layout {
            layout::load(&path)
                .and_then(|state| area.update(cx, |area, cx| area.load(state, window, cx)))
        } else {
            Err(anyhow::anyhow!("저장된 배치 없음"))
        };
        let (status, saving_allowed) = match restored {
            Ok(()) => ("저장된 배치 복원 완료".into(), true),
            Err(error) => {
                Self::set_default(&area, &panels, window, cx);
                if has_saved_layout {
                    match layout::backup_invalid(&path) {
                        Ok(backup) => (
                            format!("배치 복원 실패. 원본 백업: {}", backup.display()),
                            true,
                        ),
                        Err(backup_error) => (
                            format!(
                                "배치 복원·백업 실패. 원본 보호를 위해 저장 중지: {error:#}; {backup_error:#}"
                            ),
                            false,
                        ),
                    }
                } else {
                    (format!("기본 배치: {error:#}"), true)
                }
            }
        };
        let changed = cx.subscribe_in(&area, window, |this, _, event, window, cx| {
            if matches!(event, DockEvent::LayoutChanged) {
                this.save_task = Some(cx.spawn_in(window, async move |workspace, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let _ = workspace.update_in(cx, |workspace, _, cx| workspace.save(cx));
                }));
            }
        });
        let quit_area = area.clone();
        let quit_path = path.clone();
        let quitting = cx.on_app_quit(move |_, cx| {
            let result = if saving_allowed {
                let state = quit_area.read(cx).dump(cx);
                layout::save(&quit_path, &state)
            } else {
                Ok(())
            };
            async move {
                if let Err(error) = result {
                    eprintln!("배치 저장 실패: {error:#}");
                }
            }
        });
        let smoke_task = std::env::args().any(|arg| arg == "--smoke-test").then(|| {
            cx.spawn_in(window, async move |workspace, cx| {
                let visual = std::env::args().any(|arg| arg == "--visual-check");
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    for panel in &workspace.panels {
                        panel.update(cx, |panel, cx| panel.seed_smoke_draft(window, cx));
                    }
                });
                if std::env::args().any(|arg| arg == "--smoke-shell-integration") {
                    let sent = workspace.update_in(cx, |workspace, _, cx| workspace.panels[0].update(cx, |panel, _| panel.send_shell_integration_smoke()));
                    if !matches!(sent, Ok(Ok(()))) {
                        let _ = std::fs::write(smoke_report(), br#"{"passed":false,"error":"shell fixture send failed"}"#);
                        let _ = cx.update(|_, cx| cx.quit());
                        return;
                    }
                }
                for (width, height) in [(640., 480.), (960., 600.), (1280., 820.)] {
                    for index in if visual { [3, 2, 1, 0] } else { [1, 2, 3, 0] } {
                    let result = workspace.update_in(cx, |workspace, window, cx| {
                        workspace.panels[index].update(cx, |panel, _| panel.clear_smoke_bounds());
                        window.resize(size(px(width), px(height)));
                        Self::set_compact_active(&workspace.area, &workspace.panels, index, window, cx);
                        window.refresh();
                        Ok::<(), anyhow::Error>(())
                    });
                    if !matches!(result, Ok(Ok(()))) {
                        let _ = std::fs::write(
                            smoke_report(),
                            br#"{"passed":false,"error":"compact layout failed"}"#,
                        );
                        let _ = cx.update(|_, cx| cx.quit());
                        return;
                    }
                    cx.background_executor()
                        .timer(if visual && width == 640. { Duration::from_secs(15) } else { Duration::from_millis(300) })
                        .await;
                    let result = workspace.update_in(cx, |workspace, window, cx| {
                        workspace.panels[index].update(cx, |panel, cx| {
                            panel.verify_viewport(window)?;
                            panel.verify_focus_and_draft(window, cx)
                        })
                    });
                    if !matches!(result, Ok(Ok(()))) {
                        let report = serde_json::json!({"passed": false, "panel": index, "size": [width, height], "error": format!("{result:?}")});
                        let _ = std::fs::write(smoke_report(), serde_json::to_vec(&report).unwrap());
                        let _ = cx.update(|_, cx| cx.quit());
                        return;
                    }
                    }
                }
                let restored = workspace.update_in(cx, |workspace, window, cx| {
                    let state = workspace.area.read(cx).dump(cx);
                    layout::save(&workspace.path, &state)?;
                    let state = layout::load(&workspace.path)?;
                    workspace.area.update(cx, |area, cx| area.load(state, window, cx))
                });
                if !matches!(restored, Ok(Ok(()))) {
                    let report = serde_json::json!({"passed": false, "error": format!("compact restore: {restored:?}")});
                    let _ = std::fs::write(smoke_report(), serde_json::to_vec(&report).unwrap());
                    let _ = cx.update(|_, cx| cx.quit());
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    let result = workspace.panels[0].read(cx).verify_viewport(window)
                        .and_then(|()| if std::env::args().any(|arg| arg == "--smoke-layout-recovery") { layout::verify_smoke_backup(&workspace.path) } else { Ok(()) })
                        .and_then(|()| if std::env::args().any(|arg| arg == "--smoke-shell-integration") { workspace.panels[0].read(cx).verify_shell_integration_smoke() } else { Ok(()) })
                        .and_then(|()| workspace.smoke_test(window, cx));
                    let report = match result {
                        Ok(pids) => serde_json::json!({"passed": true, "pids": pids, "viewports": [[640,480],[960,600],[1280,820]], "panel_checks": 12, "focus_and_drafts": true, "powershell_integration_signals": workspace.panels[3].read(cx).metrics().initial_integration_signals(), "shell_integration_block": std::env::args().any(|arg| arg == "--smoke-shell-integration"), "embedded_model_selector": cfg!(feature = "embedded-ai") && std::env::args().any(|arg| arg == "--smoke-embedded-ui")}),
                        Err(error) => {
                            serde_json::json!({"passed": false, "error": format!("{error:#}")})
                        }
                    };
                    let _ =
                        std::fs::write(smoke_report(), serde_json::to_vec_pretty(&report).unwrap());
                    cx.quit();
                });
            })
        });
        Self {
            area,
            panels,
            path,
            status,
            saving_allowed,
            _subscriptions: vec![changed, quitting],
            save_task: None,
            _smoke_task: smoke_task,
        }
    }

    fn smoke_test(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<[Option<u32>; 2]> {
        self.panels[0].update(cx, |panel, cx| panel.verify_ime_callbacks(window, cx))?;
        self.panels[0].update(cx, |panel, cx| panel.verify_approval_guard(cx))?;
        let before = self.panels[0].read(cx).metrics();
        anyhow::ensure!(
            before.initial_pids().iter().all(Option::is_some),
            "두 PTY가 모두 시작되어야 합니다"
        );
        anyhow::ensure!(
            before.initial_bytes().iter().all(|count| *count > 0),
            "두 PTY에서 출력이 수신되어야 합니다"
        );
        let mut reordered = self.panels.clone();
        reordered.swap(0, 1);
        Self::set_default(&self.area, &reordered, window, cx);
        let state = self.area.read(cx).dump(cx);
        layout::save(&self.path, &state)?;
        let restored = layout::load(&self.path)?;
        self.area
            .update(cx, |area, cx| area.load(restored, window, cx))?;
        let after = self.panels[0].read(cx).metrics();
        anyhow::ensure!(
            before.initial_pids() == after.initial_pids(),
            "도킹 재구성 후 PTY가 다시 생성됨"
        );
        Ok(after.initial_pids())
    }

    fn set_default(
        area: &Entity<DockArea>,
        panels: &[Entity<LabPanel>],
        window: &mut Window,
        cx: &mut App,
    ) {
        let left = DockLayout::v_split()
            .child(
                DockLayout::tabs().panel_view(panel_handle(panels[0].clone()), cx),
                None,
            )
            .child(
                DockLayout::tabs().panel_view(panel_handle(panels[1].clone()), cx),
                None,
            );
        let right = DockLayout::v_split()
            .child(
                DockLayout::tabs().panel_view(panel_handle(panels[2].clone()), cx),
                None,
            )
            .child(
                DockLayout::tabs().panel_view(panel_handle(panels[3].clone()), cx),
                Some(px(260.)),
            );
        let center = DockLayout::h_split()
            .child(left, None)
            .child(right, Some(px(430.)));
        area.update(cx, |area, cx| area.set_center(center, window, cx));
    }

    fn set_compact(
        area: &Entity<DockArea>,
        panels: &[Entity<LabPanel>],
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::set_compact_active(area, panels, 0, window, cx);
    }

    fn set_compact_active(
        area: &Entity<DockArea>,
        panels: &[Entity<LabPanel>],
        active: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut tabs = DockLayout::tabs();
        for panel in panels {
            tabs = tabs.panel_view(panel_handle(panel.clone()), cx);
        }
        let center = DockLayout::h_split().child(tabs.active_index(active), None);
        area.update(cx, |area, cx| area.set_center(center, window, cx));
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.saving_allowed {
            self.status = "원본 배치 보호 중: 백업 실패로 저장하지 않았습니다".into();
            cx.notify();
            return;
        }
        let state: DockAreaState = self.area.read(cx).dump(cx);
        self.status = match layout::save(&self.path, &state) {
            Ok(()) => "배치 저장 완료".into(),
            Err(error) => format!("배치 저장 실패: {error:#}"),
        };
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_between()
                    .items_center()
                    .p_3()
                    .child("LUM · GPUI Kit 작업 공간 실험")
                    .child(
                        Button::new("compact-layout")
                            .ghost()
                            .label("탭 배치")
                            .on_click(cx.listener(|this, _, window, cx| {
                                Self::set_compact(&this.area, &this.panels, window, cx);
                                this.save(cx);
                            })),
                    )
                    .child(
                        Button::new("reset-layout")
                            .ghost()
                            .label("배치 초기화")
                            .on_click(cx.listener(|this, _, window, cx| {
                                Self::set_default(&this.area, &this.panels, window, cx);
                                this.save(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.area.clone()),
            )
            .child(
                div()
                    .p_2()
                    .min_w_0()
                    .text_xs()
                    .truncate()
                    .child(self.status.clone()),
            )
    }
}

fn smoke_report() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/smoke-report.json")
}

fn main() {
    if std::env::args().any(|arg| arg == "--smoke-layout-recovery") {
        if !std::env::args().any(|arg| arg == "--smoke-test") {
            eprintln!("배치 복구 시험에는 --smoke-test가 필요합니다");
            std::process::exit(1);
        }
        use std::io::Write;
        let fixture = layout::path();
        let result = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&fixture)
            .and_then(|mut file| file.write_all(layout::SMOKE_INVALID_LAYOUT));
        if let Err(error) = result {
            eprintln!("배치 복구 시험 파일 생성 실패: {error}");
            std::process::exit(1);
        }
    }
    if std::env::args().any(|arg| arg == "--smoke-shell-integration")
        && (!cfg!(windows)
            || !std::env::args().any(|arg| arg == "--smoke-test")
            || !pty::powershell_integration_requested())
    {
        eprintln!("셸 통합 시험에는 Windows, --smoke-test, --powershell-integration이 필요합니다");
        std::process::exit(1);
    }
    if std::env::args().any(|arg| arg == "--embedded-cancel-smoke") {
        #[cfg(feature = "embedded-ai")]
        match ai::smoke_test_embedded_cancel() {
            Ok(()) => {
                println!("내장 모델 중단과 재추론 검증 통과");
                return;
            }
            Err(error) => {
                eprintln!("내장 모델 중단 검증 실패: {error:#}");
                std::process::exit(1);
            }
        }
        #[cfg(not(feature = "embedded-ai"))]
        {
            eprintln!("내장 AI 기능을 포함해 빌드해야 합니다");
            std::process::exit(1);
        }
    }
    if std::env::args().any(|arg| arg == "--embedded-smoke") {
        #[cfg(feature = "embedded-ai")]
        match ai::smoke_test_embedded() {
            Ok(()) => {
                println!("내장 모델 로딩과 추론 검증 통과");
                return;
            }
            Err(error) => {
                eprintln!("내장 모델 검증 실패: {error:#}");
                std::process::exit(1);
            }
        }
        #[cfg(not(feature = "embedded-ai"))]
        {
            eprintln!("내장 AI 기능을 포함해 빌드해야 합니다");
            std::process::exit(1);
        }
    }
    let smoke = std::env::args().any(|arg| arg == "--smoke-test");
    if smoke {
        let _ = std::fs::remove_file(smoke_report());
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(size(px(1280.), px(820.)), cx)),
                show: true,
                focus: !smoke,
                ..Default::default()
            };
            if let Err(error) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Workspace::new(window, cx))
            }) {
                eprintln!("GPUI 창을 열지 못했습니다: {error:#}");
                cx.quit();
            }
        });
    if smoke {
        let report = std::fs::read(smoke_report())
            .ok()
            .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok());
        if report
            .as_ref()
            .and_then(|value| value.get("passed"))
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            eprintln!("GPUI 초기화 검증 실패: {report:?}");
            std::process::exit(1);
        }
        println!("GPUI 초기화·IME 콜백·도킹 복원·PTY 유지 검증 통과");
    }
}
