mod ai;
mod layout;
mod panel;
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
        let restored = if path.exists() {
            layout::load(&path)
                .and_then(|state| area.update(cx, |area, cx| area.load(state, window, cx)))
        } else {
            Err(anyhow::anyhow!("저장된 배치 없음"))
        };
        let status = match restored {
            Ok(()) => "저장된 배치 복원 완료".into(),
            Err(error) => {
                Self::set_default(&area, &panels, window, cx);
                format!("기본 배치: {error:#}")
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
            let state = quit_area.read(cx).dump(cx);
            let result = layout::save(&quit_path, &state);
            async move {
                if let Err(error) = result {
                    eprintln!("배치 저장 실패: {error:#}");
                }
            }
        });
        let smoke_task = std::env::args().any(|arg| arg == "--smoke-test").then(|| {
            cx.spawn_in(window, async move |workspace, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    let result = workspace.smoke_test(window, cx);
                    let report = match result {
                        Ok(pids) => serde_json::json!({"passed": true, "pids": pids}),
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
        let before = self.panels[0].read(cx).metrics();
        anyhow::ensure!(
            before.pids.iter().all(Option::is_some),
            "두 PTY가 모두 시작되어야 합니다"
        );
        anyhow::ensure!(
            before.bytes.iter().all(|count| *count > 0),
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
            before.pids == after.pids,
            "도킹 재구성 후 PTY가 다시 생성됨"
        );
        Ok(after.pids)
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

    fn save(&mut self, cx: &mut Context<Self>) {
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
                    .justify_between()
                    .items_center()
                    .p_3()
                    .child("LUM · GPUI Kit 작업 공간 실험")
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
            .child(div().flex_1().min_h_0().min_w_0().child(self.area.clone()))
            .child(div().p_2().text_xs().child(self.status.clone()))
    }
}

fn smoke_report() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/smoke-report.json")
}

fn main() {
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
                show: !smoke,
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
        println!("GPUI 초기화·도킹 복원·PTY 유지 검증 통과");
    }
}
