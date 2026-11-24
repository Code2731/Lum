use crate::{
    ai::{AiEvent, AiRequest},
    ime, layout, mouse,
    pty::{PtyEvent, PtySession},
    terminal,
};
use gpui_kit::base::Disableable;
use gpui_kit::base::ElementExt;
use gpui_kit::component::{
    ActiveTheme, IndexPath,
    button::{Button, ButtonVariants},
    dock::{BasePanel, Panel, PanelEvent},
    input::{Input, InputEvent, InputState},
    select::{SearchableVec, Select, SelectItem, SelectState},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SMOKE_ANSWER: &str = "레이아웃 시험용 응답입니다. 외부 AI 요청은 실행하지 않았습니다. 긴 응답이 입력창과 중단 버튼을 밀어내지 않는지 확인합니다.\n";

#[derive(Clone)]
pub struct EmbeddedModelChoice {
    label: String,
    key: Option<lum_model_key::ModelKey>,
}

impl SelectItem for EmbeddedModelChoice {
    type Value = Option<lum_model_key::ModelKey>;

    fn title(&self) -> SharedString {
        self.label.clone().into()
    }
    fn value(&self) -> &Self::Value {
        &self.key
    }
}

fn embedded_model_choices(
    models: Vec<lum_model_key::ModelKey>,
    selected: Option<&lum_model_key::ModelKey>,
) -> Vec<EmbeddedModelChoice> {
    let mut choices = vec![EmbeddedModelChoice {
        label: "기존 LUM의 저장 모델".into(),
        key: None,
    }];
    let selected_missing = selected.is_some_and(|key| !models.contains(key));
    for key in models
        .into_iter()
        .chain(selected.filter(|_| selected_missing).cloned())
    {
        let (model_dir, detail) = match &key {
            lum_model_key::ModelKey::Gguf {
                model_dir,
                gguf_file,
            } => (model_dir, gguf_file.clone()),
            lum_model_key::ModelKey::Isq {
                model_path,
                isq_type,
            } => (model_path, format!("BF16 / {isq_type}")),
            lum_model_key::ModelKey::Lora {
                model_dir,
                gguf_file,
                ..
            } => (model_dir, format!("{gguf_file} / LoRA")),
        };
        let folder = std::path::Path::new(model_dir)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| model_dir.clone());
        let suffix = if selected_missing && Some(&key) == selected {
            " (목록에서 사라짐)"
        } else {
            ""
        };
        choices.push(EmbeddedModelChoice {
            label: format!("{folder} / {detail}{suffix}"),
            key: Some(key.clone()),
        });
    }
    choices
}

#[derive(Default, Clone, PartialEq)]
pub struct TerminalMetrics {
    pub pid: Option<u32>,
    pub bytes: usize,
    pub command_blocks: usize,
    pub powershell_integration: Option<bool>,
    pub recent_blocks: Vec<crate::blocks::BlockSummary>,
}

#[derive(Default, Clone, PartialEq)]
pub struct Metrics {
    pub terminals: BTreeMap<usize, TerminalMetrics>,
    pub ai_tokens: usize,
    pub native_text_bytes: usize,
    pub selected_block: Option<(usize, crate::blocks::BlockSummary)>,
}

impl Metrics {
    pub fn initial_pids(&self) -> [Option<u32>; 2] {
        [0, 1].map(|id| self.terminals.get(&id).and_then(|terminal| terminal.pid))
    }
    pub fn initial_bytes(&self) -> [usize; 2] {
        [0, 1].map(|id| self.terminals.get(&id).map_or(0, |terminal| terminal.bytes))
    }
    pub fn initial_integration_signals(&self) -> [Option<bool>; 2] {
        [0, 1].map(|id| {
            self.terminals
                .get(&id)
                .and_then(|terminal| terminal.powershell_integration)
        })
    }
}

fn recent_block_lines(metrics: &Metrics) -> Vec<String> {
    metrics
        .terminals
        .iter()
        .flat_map(|(&index, terminal)| {
            terminal
                .recent_blocks
                .iter()
                .map(move |block| format!("터미널 {}: {}", index + 1, block.display()))
        })
        .collect()
}

fn integration_label(status: Option<bool>) -> &'static str {
    match status {
        Some(true) => "준비 신호 수신",
        Some(false) => "실패 신호 수신",
        None => "신호 없음",
    }
}

fn block_output_preview(block: &crate::blocks::CommandBlock) -> (String, bool) {
    let mut chars = block.output.chars();
    let preview = chars.by_ref().take(4096).collect();
    (preview, chars.next().is_some())
}

fn ai_prompt_with_block(
    question: &str,
    selected: Option<&(usize, crate::blocks::BlockSummary)>,
) -> String {
    let Some((terminal, summary)) = selected else {
        return question.to_owned();
    };
    let (output, preview_truncated) = block_output_preview(&summary.block);
    let truncated = preview_truncated || summary.block.truncated;
    format!(
        "{question}\n\n[터미널 {} 블록: 참고 데이터]\n명령: {}\n출력:\n{}{}\n[터미널 블록 끝]",
        terminal + 1,
        summary.command,
        output,
        if truncated {
            "\n[출력 일부만 포함]"
        } else {
            ""
        }
    )
}

pub enum Content {
    Terminal {
        session: Option<PtySession>,
        parser: vt100::Parser,
        blocks: crate::blocks::BlockTracker,
        index: usize,
    },
    Ai {
        request: Option<AiRequest>,
        answer: String,
        base: Entity<InputState>,
        model: Entity<InputState>,
        embedded_model: Entity<SelectState<SearchableVec<EmbeddedModelChoice>>>,
        models_refreshing: bool,
        embedded: bool,
    },
    Inspector,
}

pub struct LabPanel {
    pub index: usize,
    content: Content,
    input: Entity<InputState>,
    status: String,
    metrics: Arc<Mutex<Metrics>>,
    _subscriptions: Vec<Subscription>,
    _poll: Task<()>,
    last_metrics: Metrics,
    terminal_focus: FocusHandle,
    direct_input: bool,
    pending_paste: Option<String>,
    mouse_bounds: Rc<RefCell<Option<(Bounds<Pixels>, f32)>>>,
    mouse_reporter: mouse::Reporter,
    wheel: mouse::Wheel,
    composition: ime::Composition,
    selection: Option<terminal::Selection>,
    selection_screen: Option<vt100::Screen>,
    body_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    embedded_model_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    refresh_model_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    ai_answer_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    inspected_block: Option<(usize, crate::blocks::BlockSummary)>,
    attached_ai_block: Option<(usize, crate::blocks::BlockSummary)>,
    model_config_status: String,
    history_open: bool,
    history_generation: u64,
    history_lines: Vec<crate::history::Entry>,
    history_status: String,
    server_models: Vec<String>,
    server_models_base: String,
    server_models_loading: bool,
    server_models_generation: u64,
}

impl LabPanel {
    pub fn new(
        index: usize,
        metrics: Arc<Mutex<Metrics>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if index < 2 {
                "명령 입력 후 Enter"
            } else {
                "AI 질문 입력 후 Enter"
            })
        });
        let mut status = String::new();
        let content = match index {
            0 | 1 => {
                metrics.lock().unwrap().terminals.entry(index).or_default();
                #[cfg(not(test))]
                let session = match PtySession::start() {
                    Ok(session) => {
                        metrics
                            .lock()
                            .unwrap()
                            .terminals
                            .entry(index)
                            .or_default()
                            .pid = session.pid();
                        status = format!("PTY PID {:?}", session.pid());
                        Some(session)
                    }
                    Err(error) => {
                        status = format!("PTY 시작 실패: {error:#}");
                        None
                    }
                };
                #[cfg(test)]
                let session = None;
                Content::Terminal {
                    session,
                    parser: vt100::Parser::new(24, 100, 1000),
                    blocks: crate::blocks::BlockTracker::default(),
                    index,
                }
            }
            2 => {
                let base = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder("OpenAI 호환 주소: http://127.0.0.1:8080/v1")
                });
                let model =
                    cx.new(|cx| InputState::new(window, cx).placeholder("서버에 로드된 모델 이름"));
                let choices = embedded_model_choices(Vec::new(), None);
                let embedded_model = cx.new(|cx| {
                    SelectState::new(
                        SearchableVec::new(choices),
                        Some(IndexPath::new(0)),
                        window,
                        cx,
                    )
                    .searchable(true)
                });
                for (state, key) in [
                    (&base, "LUM_GPUI_AI_BASE_URL"),
                    (&model, "LUM_GPUI_AI_MODEL"),
                ] {
                    if let Ok(value) = std::env::var(key) {
                        state.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                if status.is_empty() {
                    status = "주소와 모델을 설정하면 실제 스트리밍 요청을 보냅니다".into();
                }
                Content::Ai {
                    request: None,
                    answer: String::new(),
                    base,
                    model,
                    embedded_model,
                    models_refreshing: false,
                    embedded: false,
                }
            }
            _ => Content::Inspector,
        };
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submit(window, cx);
            }
        });
        let poll = cx.spawn_in(window, async move |panel, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                if panel.update_in(cx, |panel, _, cx| panel.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let terminal_focus = cx.focus_handle();
        let blur = cx.on_blur(&terminal_focus, window, |this, _, cx| {
            if this.composition.marked().is_some() {
                this.composition.cancel();
                this.status = "포커스 변경으로 미확정 조합을 취소했습니다".into();
                cx.notify();
            }
        });
        Self {
            index,
            content,
            input,
            status,
            metrics,
            _subscriptions: vec![subscription, blur],
            _poll: poll,
            last_metrics: Metrics::default(),
            terminal_focus,
            direct_input: false,
            pending_paste: None,
            mouse_bounds: Rc::new(RefCell::new(None)),
            mouse_reporter: mouse::Reporter::default(),
            wheel: mouse::Wheel::default(),
            composition: ime::Composition::default(),
            selection: None,
            selection_screen: None,
            body_bounds: Rc::new(RefCell::new(None)),
            embedded_model_bounds: Rc::new(RefCell::new(None)),
            refresh_model_bounds: Rc::new(RefCell::new(None)),
            ai_answer_bounds: Rc::new(RefCell::new(None)),
            inspected_block: None,
            attached_ai_block: None,
            history_open: false,
            history_generation: 0,
            history_lines: Vec::new(),
            history_status: String::new(),
            server_models: Vec::new(),
            server_models_base: String::new(),
            server_models_loading: false,
            server_models_generation: 0,
            model_config_status: if index == 3 {
                crate::model_config::status()
            } else {
                String::new()
            },
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics.lock().unwrap().clone()
    }

    pub fn send_shell_integration_smoke(&mut self) -> anyhow::Result<()> {
        if let Content::Terminal {
            session: Some(session),
            ..
        } = &mut self.content
        {
            session.write(b"Write-Output ('LUM_'+'BLOCK_SMOKE')\r")?;
            Ok(())
        } else {
            anyhow::bail!("셸 통합 시험용 터미널이 없습니다")
        }
    }

    pub fn verify_shell_integration_smoke(&self) -> anyhow::Result<()> {
        let metrics = self.metrics();
        anyhow::ensure!(
            metrics.initial_integration_signals()[0] == Some(true),
            "셸 통합 준비 신호 없음"
        );
        let found = metrics.terminals.get(&0).is_some_and(|terminal| {
            terminal.recent_blocks.iter().any(|summary| {
                summary.block.command == "Write-Output ('LUM_'+'BLOCK_SMOKE')"
                    && summary.block.output.contains("LUM_BLOCK_SMOKE")
                    && summary.block.success == Some(true)
            })
        });
        anyhow::ensure!(found, "인스펙터에 셸 명령 블록이 도착하지 않았습니다");
        Ok(())
    }

    fn refresh_server_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Content::Ai {
            base,
            request,
            embedded,
            ..
        } = &self.content
        else {
            return;
        };
        if *embedded || request.is_some() || self.server_models_loading {
            return;
        }
        let address = base.read(cx).value().trim().to_string();
        if address.is_empty() {
            self.status = "서버 주소를 입력하세요".into();
            cx.notify();
            return;
        }
        self.server_models.clear();
        self.server_models_base.clear();
        self.server_models_loading = true;
        self.server_models_generation = self.server_models_generation.wrapping_add(1);
        let generation = self.server_models_generation;
        self.status = "서버 모델 목록을 확인 중입니다".into();
        let lookup_address = address.clone();
        let lookup = cx.background_executor().spawn(async move {
            crate::ai::list_server_models(&lookup_address).map_err(|error| format!("{error:#}"))
        });
        cx.spawn_in(window, async move |panel, cx| {
            let result = lookup.await;
            let _ = panel.update_in(cx, |panel, _, cx| {
                panel.finish_server_models_lookup(generation, address, result, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_server_models_lookup(
        &mut self,
        generation: u64,
        address: String,
        result: Result<Vec<String>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.server_models_generation != generation {
            return;
        }
        self.server_models_loading = false;
        let still_current = match &self.content {
            Content::Ai {
                base,
                embedded,
                request,
                ..
            } => !embedded && request.is_none() && base.read(cx).value().trim() == address,
            _ => false,
        };
        if !still_current {
            if matches!(
                &self.content,
                Content::Ai {
                    embedded: false,
                    request: None,
                    ..
                }
            ) {
                self.status = "서버 주소가 바뀌어 모델 목록을 버렸습니다".into();
            }
        } else {
            match result {
                Ok(models) => {
                    self.status = if models.is_empty() {
                        "서버가 사용 가능한 모델을 반환하지 않았습니다"
                    } else {
                        "서버 모델을 선택하세요"
                    }
                    .into();
                    self.server_models = models;
                    self.server_models_base = address;
                }
                Err(error) => self.status = format!("모델 목록 오류: {error}"),
            }
        }
        cx.notify();
    }

    fn import_external_address_from(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Content::Ai { base, request, .. } = &mut self.content else {
            return;
        };
        if request.is_some() {
            return;
        }
        match crate::model_config::saved_external_api_base(path) {
            Ok(Some(url)) => {
                base.update(cx, |input, cx| input.set_value(url, window, cx));
                self.status = "기존 서버 주소를 불러왔습니다. 모델 이름을 확인하세요".into();
            }
            Ok(None) => self.status = "기존 LUM에 저장된 외부 서버 주소가 없습니다".into(),
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    fn open_history_from(
        &mut self,
        path: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history_generation = self.history_generation.wrapping_add(1);
        let generation = self.history_generation;
        self.history_open = true;
        self.history_lines.clear();
        self.history_status = "기존 명령 기록을 읽는 중입니다".into();
        let load = cx
            .background_executor()
            .spawn(async move { crate::history::recent(&path) });
        cx.spawn_in(window, async move |panel, cx| {
            let result = load.await;
            let _ = panel.update_in(cx, |panel, _, cx| {
                if !panel.history_open || panel.history_generation != generation {
                    return;
                }
                match result {
                    Ok(lines) => {
                        panel.history_status = if lines.is_empty() {
                            "기존 명령 기록이 없습니다"
                        } else {
                            "최근 명령 기록 (읽기 전용)"
                        }
                        .into();
                        panel.history_lines = lines;
                    }
                    Err(error) => panel.history_status = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn refresh_embedded_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = dirs::home_dir().unwrap_or_else(|| ".".into());
        self.refresh_embedded_models_from(
            window,
            cx,
            home.join(".lum_config.json"),
            home.join(".lum_mistral_models"),
        );
    }

    fn refresh_embedded_models_from(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        config: std::path::PathBuf,
        root: std::path::PathBuf,
    ) {
        let Content::Ai {
            models_refreshing,
            request,
            ..
        } = &mut self.content
        else {
            return;
        };
        if *models_refreshing || request.is_some() {
            return;
        }
        *models_refreshing = true;
        self.status = "모델 목록을 확인 중입니다".into();
        cx.notify();
        let scan = cx
            .background_executor()
            .spawn(async move { crate::model_config::available_models(&config, &root) });
        cx.spawn_in(window, async move |panel, cx| {
            let result = scan.await;
            let _ = panel.update_in(cx, |panel, window, cx| {
                let Content::Ai {
                    embedded_model,
                    models_refreshing,
                    embedded,
                    request,
                    ..
                } = &mut panel.content
                else {
                    return;
                };
                *models_refreshing = false;
                let show_status = *embedded && request.is_none();
                match result {
                    Ok(models) => {
                        let selected = embedded_model.read(cx).selected_value().cloned().flatten();
                        let missing = selected.as_ref().is_some_and(|key| !models.contains(key));
                        let empty = models.is_empty();
                        let choices = embedded_model_choices(models, selected.as_ref());
                        embedded_model.update(cx, |state, cx| {
                            state.set_items(SearchableVec::new(choices), window, cx);
                            state.set_selected_value(&selected, window, cx);
                        });
                        if show_status {
                            panel.status = if missing {
                                "선택한 모델이 목록에서 사라졌습니다. 파일을 확인하세요"
                            } else if empty {
                                "모델 목록이 비어 있습니다. 저장 모델은 선택할 수 있습니다"
                            } else {
                                "모델 목록을 갱신했습니다"
                            }
                            .into();
                        }
                    }
                    Err(error) => {
                        if show_status {
                            panel.status = format!("모델 목록 오류: {error}");
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_smoke_bounds(&mut self) {
        *self.body_bounds.borrow_mut() = None;
        *self.mouse_bounds.borrow_mut() = None;
        *self.embedded_model_bounds.borrow_mut() = None;
        *self.refresh_model_bounds.borrow_mut() = None;
    }

    pub fn verify_viewport(&self, window: &Window) -> anyhow::Result<()> {
        let stored = self.body_bounds.borrow();
        let bounds = stored
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("패널 본문이 배치되지 않았습니다"))?;
        let viewport = window.viewport_size();
        anyhow::ensure!(
            bounds.size.width >= px(200.) && bounds.size.height >= px(terminal::ROW_HEIGHT),
            "패널 {} 표시 영역이 없습니다: {bounds:?}, 창: {viewport:?}",
            self.index
        );
        anyhow::ensure!(
            bounds.origin.x >= px(0.)
                && bounds.origin.y >= px(0.)
                && bounds.origin.x + bounds.size.width <= viewport.width + px(1.)
                && bounds.origin.y + bounds.size.height <= viewport.height + px(1.),
            "패널 {}이 창 경계를 벗어났습니다: {bounds:?}, 창: {viewport:?}",
            self.index
        );
        if matches!(self.content, Content::Terminal { .. }) {
            let grid = self.mouse_bounds.borrow();
            let (grid, _) = grid
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("터미널 격자가 배치되지 않았습니다"))?;
            anyhow::ensure!(
                grid.size.width >= px(200.) && grid.size.height >= px(terminal::ROW_HEIGHT),
                "터미널 격자가 축소됐습니다: {grid:?}"
            );
        }
        if matches!(&self.content, Content::Ai { embedded: true, .. }) {
            for (label, stored) in [
                ("내장 모델 선택기", &self.embedded_model_bounds),
                ("모델 목록 새로고침", &self.refresh_model_bounds),
            ] {
                let stored = stored.borrow();
                let bounds = stored
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("{label}이 배치되지 않았습니다"))?;
                anyhow::ensure!(
                    bounds.size.width >= px(100.)
                        && bounds.size.height > px(0.)
                        && bounds.origin.x >= px(0.)
                        && bounds.origin.y >= px(0.)
                        && bounds.origin.x + bounds.size.width <= viewport.width + px(1.)
                        && bounds.origin.y + bounds.size.height <= viewport.height + px(1.),
                    "{label}이 창 경계를 벗어났습니다: {bounds:?}"
                );
            }
        }
        Ok(())
    }

    pub fn seed_smoke_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.index < 3 {
            self.input.update(cx, |input, cx| {
                input.set_value("한글 초안 유지 점검", window, cx)
            });
        }
        if let Content::Ai {
            answer, embedded, ..
        } = &mut self.content
        {
            *answer = SMOKE_ANSWER.repeat(30);
            if cfg!(feature = "embedded-ai")
                && std::env::args().any(|arg| arg == "--smoke-embedded-ui")
            {
                *embedded = true;
            }
            cx.notify();
        }
    }

    pub fn verify_focus_and_draft(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let focus = self.focus_handle(cx);
        focus.focus(window, cx);
        anyhow::ensure!(
            focus.is_focused(window),
            "패널 {} 포커스 설정 실패",
            self.index
        );
        if self.index < 3 {
            anyhow::ensure!(
                self.input.read(cx).value().as_str() == "한글 초안 유지 점검",
                "패널 {} 초안 손실",
                self.index
            );
        }
        if let Content::Ai { answer, .. } = &self.content {
            anyhow::ensure!(
                *answer == SMOKE_ANSWER.repeat(30),
                "탭 전환 후 AI 응답 손실"
            );
        }
        Ok(())
    }

    pub fn verify_ime_callbacks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.direct_input = true;
        self.terminal_focus.focus(window, cx);
        anyhow::ensure!(
            self.accepts_text_input(window, cx),
            "IME 입력 포커스가 없습니다"
        );
        let before = self.metrics().native_text_bytes;
        for text in ["ㅎ", "하", "한"] {
            self.replace_and_mark_text_in_range(None, text, None, window, cx);
        }
        anyhow::ensure!(
            self.composition.text() == "한",
            "IME 조합 콜백이 연결되지 않았습니다"
        );
        anyhow::ensure!(
            self.metrics().native_text_bytes == before,
            "미확정 조합이 PTY로 전달됐습니다"
        );
        // 개행 없는 텍스트만 보내며 셸 명령은 실행하지 않는다.
        self.replace_text_in_range(None, "한", window, cx);
        self.unmark_text(window, cx);
        anyhow::ensure!(
            self.metrics().native_text_bytes == before + "한".len(),
            "IME 확정이 중복되거나 누락됐습니다"
        );
        self.replace_and_mark_text_in_range(None, "글", None, window, cx);
        self.replace_text_in_range(None, "", window, cx);
        anyhow::ensure!(
            self.metrics().native_text_bytes == before + "한".len(),
            "취소한 조합이 PTY로 전달됐습니다"
        );
        self.direct_input = false;
        self.composition.cancel();
        Ok(())
    }

    pub fn verify_approval_guard(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let count = |panel: &Self| match &panel.content {
            Content::Terminal {
                session: Some(session),
                ..
            } => session.input_bytes(),
            _ => 0,
        };
        self.direct_input = true;
        let before = count(self);
        let pending = "승인 전 전달 금지\n두 번째 줄".to_owned();
        self.paste_text(pending.clone(), false, cx);
        for key in ["enter", "tab", "ctrl-c", "escape", "up", "backspace"] {
            self.terminal_key(
                &KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                cx,
            );
        }
        self.committed_text("전달 금지".into(), cx);
        self.paste_text("대체 금지".into(), false, cx);
        anyhow::ensure!(
            count(self) == before,
            "승인 대기 중 PTY 입력이 전달됐습니다"
        );
        anyhow::ensure!(
            self.pending_paste.as_ref() == Some(&pending),
            "승인 대기 내용이 변경됐습니다"
        );
        self.pending_paste = None;
        // 취소 후에도 개행 없는 텍스트만 보내며 셸 명령은 실행하지 않는다.
        self.committed_text("복귀".into(), cx);
        anyhow::ensure!(
            count(self) == before + "복귀".len(),
            "취소 후 입력이 복구되지 않았습니다"
        );
        self.direct_input = false;
        Ok(())
    }

    fn mouse_report(
        &mut self,
        event: mouse::Event,
        position: Point<Pixels>,
        modifiers: Modifiers,
        clamp: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.direct_input || self.pending_paste.is_some() {
            return false;
        }
        let bounds = self.mouse_bounds.borrow().clone();
        let Some((bounds, width)) = bounds else {
            return false;
        };
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            if parser.screen().scrollback() > 0 {
                return false;
            }
            let (rows, cols) = parser.screen().size();
            let grid = mouse::Grid {
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
                cell_width: width,
                rows,
                cols,
            };
            let Some((col, row)) = grid.cell(
                f32::from(position.x - bounds.origin.x),
                f32::from(position.y - bounds.origin.y),
                clamp,
            ) else {
                return false;
            };
            let modifiers =
                4 * modifiers.shift as u8 + 8 * modifiers.alt as u8 + 16 * modifiers.control as u8;
            if let Some(bytes) = self.mouse_reporter.report(
                parser.screen().mouse_protocol_mode(),
                parser.screen().mouse_protocol_encoding(),
                event,
                col,
                row,
                modifiers,
            ) {
                if let Err(error) = session.write(&bytes) {
                    self.status = format!("마우스 입력 실패: {error:#}");
                    cx.notify();
                }
                cx.stop_propagation();
                return true;
            }
        }
        false
    }

    fn selection_cell(&self, position: Point<Pixels>, clamp: bool) -> Option<(u16, u16)> {
        let (bounds, width) = self.mouse_bounds.borrow().as_ref().cloned()?;
        let Content::Terminal { parser, .. } = &self.content else {
            return None;
        };
        let (rows, cols) = self
            .selection_screen
            .as_ref()
            .unwrap_or_else(|| parser.screen())
            .size();
        let grid = mouse::Grid {
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            cell_width: width,
            rows,
            cols,
        };
        grid.cell(
            f32::from(position.x - bounds.origin.x),
            f32::from(position.y - bounds.origin.y),
            clamp,
        )
        .map(|(col, row)| (row, col))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection_screen.is_some()
            && !self.selection.is_some_and(|selection| selection.dragging)
        {
            self.clear_selection();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let selectable = matches!(&self.content, Content::Terminal { parser, .. }
            if !self.direct_input || parser.screen().scrollback() > 0
                || parser.screen().mouse_protocol_mode() == vt100::MouseProtocolMode::None || event.modifiers.shift);
        if event.button == MouseButton::Left && selectable && self.composition.marked().is_none() {
            self.terminal_focus.focus(window, cx);
            self.selection =
                self.selection_cell(event.position, false)
                    .map(|cell| terminal::Selection {
                        anchor: cell,
                        end: cell,
                        dragging: true,
                    });
            if self.selection.is_some() {
                if let Content::Terminal { parser, .. } = &self.content {
                    self.selection_screen = Some(parser.screen().clone());
                    self.status = "화면을 고정해 선택 중입니다. 새 출력은 계속 수신합니다".into();
                }
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.direct_input && event.button == MouseButton::Left {
            self.terminal_focus.focus(window, cx);
        }
        if let Some(button) = mouse_button(event.button) {
            self.mouse_report(
                mouse::Event::Down(button),
                event.position,
                event.modifiers,
                false,
                cx,
            );
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left && self.selection.is_some_and(|s| s.dragging) {
            if let Some(cell) = self.selection_cell(event.position, true) {
                if let Some(selection) = &mut self.selection {
                    selection.end = cell;
                    selection.dragging = false;
                }
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !self.mouse_reporter.pressed() {
            return;
        }
        if let Some(button) = mouse_button(event.button) {
            // 화면 밖에서 버튼을 놓아도 마지막 셀에서 해제를 보내 드래그 상태를 끝낸다.
            self.mouse_report(
                mouse::Event::Up(button),
                event.position,
                event.modifiers,
                true,
                cx,
            );
        }
    }

    fn mouse_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let use_history = match &self.content {
            Content::Terminal { parser, .. } => mouse::wheel_uses_history(
                self.direct_input,
                parser.screen().mouse_protocol_mode(),
                event.modifiers.shift,
                parser.screen().scrollback(),
            ),
            _ => return,
        };
        if self.composition.marked().is_some() {
            self.wheel.reset();
            return;
        }
        let delta = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => f32::from(delta.y) / terminal::ROW_HEIGHT,
        };
        let steps = self.wheel.consume(delta);
        if steps != 0 {
            self.clear_selection();
        }
        if use_history {
            if let Content::Terminal { parser, .. } = &mut self.content {
                terminal::scroll_history(parser, steps * 3);
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        for _ in 0..steps.unsigned_abs() {
            self.mouse_report(
                mouse::Event::Wheel(steps > 0),
                event.position,
                event.modifiers,
                false,
                cx,
            );
        }
        cx.stop_propagation();
    }

    fn terminal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control
            && key.modifiers.shift
            && !key.modifiers.alt
            && !key.modifiers.platform
            && key.key.eq_ignore_ascii_case("c")
        {
            if let (Some(selection), Content::Terminal { parser, .. }) =
                (self.selection, &self.content)
            {
                let text = selection.text(
                    self.selection_screen
                        .as_ref()
                        .unwrap_or_else(|| parser.screen()),
                );
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status = "선택한 출력을 복사했습니다".into();
                }
            }
            self.clear_selection();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key.modifiers.control
            && key.modifiers.shift
            && !key.modifiers.alt
            && !key.modifiers.platform
            && key.key == "end"
            && self.composition.marked().is_none()
        {
            self.latest_output();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !self.direct_input {
            return;
        }
        if self.pending_paste.is_some() {
            // Tab은 확인 UI의 포커스 이동에 남겨 두되 PTY로 보내지 않는다.
            if key.key != "tab" {
                cx.stop_propagation();
            }
            return;
        }
        let key = &event.keystroke;
        if self.composition.marked().is_some()
            || ime::native_text_key(key, event.prefer_character_input)
        {
            return;
        }
        if key.modifiers.control
            && key.modifiers.shift
            && !key.modifiers.alt
            && !key.modifiers.platform
            && key.key.eq_ignore_ascii_case("v")
        {
            self.paste_clipboard(cx);
            cx.stop_propagation();
            return;
        }
        self.clear_selection();
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            if let Some(bytes) =
                terminal::encode_key(&event.keystroke, parser.screen().application_cursor())
            {
                parser.set_scrollback(0);
                if let Err(error) = session.write(&bytes) {
                    self.status = format!("입력 실패: {error:#}");
                }
                cx.stop_propagation();
                cx.notify();
            }
        }
    }

    fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.pending_paste.is_some() {
            return;
        }
        if self.composition.marked().is_some() {
            self.status = "조합을 확정한 뒤 붙여넣으세요".into();
            cx.notify();
            return;
        }
        match cx.read_from_clipboard().and_then(|item| item.text()) {
            Some(text) => self.paste_text(text, false, cx),
            None => {
                self.status = "클립보드에 텍스트가 없습니다".into();
                cx.notify();
            }
        }
    }

    fn copy_inspected_block(&mut self, cx: &mut Context<Self>) {
        if let Some((_, summary)) = &self.inspected_block {
            cx.write_to_clipboard(ClipboardItem::new_string(summary.block.output.clone()));
            self.status = if summary.block.truncated {
                "수집 한도까지의 블록 출력을 복사했습니다"
            } else {
                "블록 출력을 복사했습니다"
            }
            .into();
            cx.notify();
        }
    }

    fn paste_text(&mut self, text: String, approved: bool, cx: &mut Context<Self>) {
        if self.pending_paste.is_some() {
            return;
        }
        self.clear_selection();
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            match terminal::prepare_paste(&text, parser.screen().bracketed_paste()) {
                Ok(paste) if paste.multiline && !approved => {
                    // 다중 행은 셸 명령을 실행할 수 있으므로 전달 전에 확인한다.
                    self.pending_paste = Some(text);
                    self.status = "다중 행 붙여넣기 확인 필요".into();
                }
                Ok(paste) => {
                    parser.set_scrollback(0);
                    self.status = match session.write(&paste.bytes) {
                        Ok(()) => "텍스트를 PTY로 전달했습니다".into(),
                        Err(error) => format!("붙여넣기 실패: {error:#}"),
                    };
                }
                Err(error) => self.status = error.to_string(),
            }
        }
        cx.notify();
    }

    fn committed_text(&mut self, text: String, cx: &mut Context<Self>) {
        if self.pending_paste.is_some() {
            return;
        }
        self.latest_output();
        if !text.is_empty() {
            if let Content::Terminal {
                session: Some(session),
                ..
            } = &mut self.content
            {
                match session.write(text.as_bytes()) {
                    Ok(()) => self.metrics.lock().unwrap().native_text_bytes += text.len(),
                    Err(error) => self.status = format!("텍스트 입력 실패: {error:#}"),
                }
            }
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_paste.is_some() {
            return;
        }
        let text = self.input.read(cx).value().to_string();
        if text.is_empty() {
            return;
        }
        self.latest_output();
        match &mut self.content {
            Content::Terminal {
                session: Some(session),
                ..
            } => {
                if let Err(error) = session.write(format!("{text}\r").as_bytes()) {
                    self.status = format!("입력 실패: {error:#}");
                }
            }
            Content::Ai {
                request,
                answer,
                base,
                model,
                embedded_model,
                models_refreshing,
                embedded,
            } => {
                if request.is_some() {
                    return;
                }
                let text = ai_prompt_with_block(&text, self.attached_ai_block.as_ref());
                if *embedded {
                    if *models_refreshing {
                        self.status = "모델 목록을 확인 중입니다".into();
                        cx.notify();
                        return;
                    }
                    #[cfg(feature = "embedded-ai")]
                    {
                        answer.clear();
                        let selected = embedded_model.read(cx).selected_value().cloned().flatten();
                        *request = Some(AiRequest::start_embedded_with_selection(text, selected));
                        self.status = "내장 모델 설정 확인 중".into();
                    }
                    #[cfg(not(feature = "embedded-ai"))]
                    {
                        let _ = embedded_model;
                        self.status = "내장 AI 기능을 포함해 빌드해야 합니다".into();
                        cx.notify();
                        return;
                    }
                } else {
                    let base = base.read(cx).value().to_string();
                    let model = model.read(cx).value().to_string();
                    if base.trim().is_empty() || model.trim().is_empty() {
                        self.status = "서버 주소와 모델 이름을 입력하세요".into();
                        cx.notify();
                        return;
                    }
                    answer.clear();
                    *request = Some(AiRequest::start(base, model, text));
                    self.status = "AI 응답 중".into();
                }
            }
            _ => return,
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        match &mut self.content {
            Content::Terminal {
                session: Some(session),
                parser,
                blocks,
                index,
            } => {
                // 읽는 양을 제한해 대량 출력 중에도 드래그와 입력을 처리한다.
                for _ in 0..32 {
                    let Ok(event) = session.events.try_recv() else {
                        break;
                    };
                    match event {
                        PtyEvent::Output(data) => {
                            parser.process(&data);
                            let previous_revision = blocks.revision();
                            blocks.feed(&data);
                            let mut metrics = self.metrics.lock().unwrap();
                            let terminal = metrics.terminals.entry(*index).or_default();
                            terminal.bytes += data.len();
                            terminal.command_blocks = blocks.completed().len();
                            terminal.powershell_integration = blocks.powershell_integration();
                            if blocks.revision() != previous_revision {
                                terminal.recent_blocks = blocks.recent_summaries(5);
                            }
                        }
                        PtyEvent::Exited => self.status = "셸 종료됨".into(),
                        PtyEvent::Error(error) => self.status = format!("PTY 오류: {error}"),
                    }
                    changed = true;
                }
            }
            Content::Ai {
                request, answer, ..
            } => {
                let selected = self.metrics.lock().unwrap().selected_block.clone();
                if selected != self.last_metrics.selected_block {
                    self.last_metrics.selected_block = selected;
                    changed = true;
                }
                let mut finished = false;
                if let Some(active) = request {
                    for _ in 0..64 {
                        let event = match active.events.try_recv() {
                            Ok(event) => event,
                            Err(std::sync::mpsc::TryRecvError::Empty) => break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                self.status = "AI 작업이 완료 응답 없이 종료됐습니다".into();
                                finished = true;
                                changed = true;
                                break;
                            }
                        };
                        match event {
                            AiEvent::Token(token) => {
                                if answer.len() + token.len() > 256 * 1024 {
                                    self.status = "응답 표시 한도를 초과해 중단했습니다".into();
                                    finished = true;
                                    break;
                                }
                                answer.push_str(&token);
                                self.metrics.lock().unwrap().ai_tokens += 1;
                            }
                            AiEvent::Finished => {
                                self.status = "AI 응답 완료".into();
                                self.attached_ai_block = None;
                                finished = true;
                            }
                            #[cfg(feature = "embedded-ai")]
                            AiEvent::Progress(message) => self.status = message,
                            AiEvent::Error(error) => {
                                self.status = error;
                                finished = true;
                            }
                        }
                        changed = true;
                        if finished {
                            break;
                        }
                    }
                }
                if finished {
                    *request = None;
                    changed = true;
                }
            }
            Content::Inspector => {
                let metrics = self.metrics();
                changed = metrics != self.last_metrics;
                self.last_metrics = metrics;
            }
            _ => {}
        }
        if changed {
            cx.notify();
        }
    }

    fn latest_output(&mut self) {
        self.clear_selection();
        if let Content::Terminal { parser, .. } = &mut self.content {
            parser.set_scrollback(0);
        }
        self.wheel.reset();
    }

    fn resize(&mut self, cols: u16, rows: u16, cx: &mut Context<Self>) {
        let changed = matches!(&self.content, Content::Terminal { session: Some(_), parser, .. } if parser.screen().size() != (rows, cols));
        if !changed {
            return;
        }
        self.clear_selection();
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            match session.resize(cols, rows) {
                Ok(()) => parser.set_size(rows, cols),
                Err(error) => self.status = format!("PTY 크기 변경 실패: {error:#}"),
            }
            cx.notify();
        }
    }

    fn clear_selection(&mut self) {
        self.selection = None;
        if self.selection_screen.take().is_some() && self.status.starts_with("화면을 고정해")
        {
            self.status = "선택 화면 고정을 해제했습니다".into();
        }
    }

    fn title_text(&self) -> &'static str {
        ["터미널 1", "터미널 2", "AI 스트림", "인스펙터"][self.index]
    }
}

impl EventEmitter<PanelEvent> for LabPanel {}

impl EntityInputHandler for LabPanel {
    fn accepts_text_input(&self, window: &mut Window, _: &mut Context<Self>) -> bool {
        self.direct_input
            && self.pending_paste.is_none()
            && self.terminal_focus.is_focused(window)
            && matches!(
                &self.content,
                Content::Terminal {
                    session: Some(_),
                    ..
                }
            )
    }
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.composition.substring(range.clone())?;
        *adjusted = Some(range);
        Some(text)
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        self.accepts_text_input(window, cx).then(|| UTF16Selection {
            range: self.composition.selection(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composition.marked()
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.accepts_text_input(window, cx) {
            let text = self.composition.unmark();
            self.committed_text(text, cx);
        } else {
            self.composition.cancel();
            cx.notify();
        }
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_text_input(window, cx) {
            return;
        }
        match self.composition.commit(range, text) {
            Ok(text) => self.committed_text(text, cx),
            Err(error) => {
                self.status = error.to_string();
                cx.notify();
            }
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_text_input(window, cx) {
            return;
        }
        self.latest_output();
        if let Err(error) = self.composition.mark(range, text, selected) {
            self.status = error.to_string();
        }
        cx.notify();
    }
    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        // OS 붙여넣기도 기존 다중 행 승인 경로를 사용한다.
        if self.accepts_text_input(window, cx) && self.composition.marked().is_none() {
            if let Some(text) = item.text() {
                self.paste_text(text, false, cx);
            }
        }
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let prefix = self.composition.substring(0..range.start)?;
        let selected = self.composition.substring(range)?;
        let (_, width) = self.mouse_bounds.borrow().as_ref().cloned()?;
        let Content::Terminal { parser, .. } = &self.content else {
            return None;
        };
        let (row, col) = parser.screen().cursor_position();
        let left = ((col + ime::columns(&prefix)) as f32 * width)
            .min(f32::from(bounds.size.width).max(0.));
        let top = (row as f32 * terminal::ROW_HEIGHT)
            .min((f32::from(bounds.size.height) - terminal::ROW_HEIGHT).max(0.));
        let available = (f32::from(bounds.size.width) - left).max(0.);
        Some(Bounds::new(
            bounds.origin + point(px(left), px(top)),
            size(
                px((ime::columns(&selected) as f32 * width)
                    .max(1.)
                    .min(available.max(1.))),
                px(terminal::ROW_HEIGHT),
            ),
        ))
    }
    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (bounds, width) = self.mouse_bounds.borrow().as_ref().cloned()?;
        let Content::Terminal { parser, .. } = &self.content else {
            return None;
        };
        let (row, col) = parser.screen().cursor_position();
        let y = f32::from(position.y - bounds.origin.y);
        if y < row as f32 * terminal::ROW_HEIGHT || y >= (row + 1) as f32 * terminal::ROW_HEIGHT {
            return None;
        }
        let x = (f32::from(position.x - bounds.origin.x) / width - col as f32).max(0.);
        let mut utf16 = 0;
        let mut prefix = String::new();
        for ch in self.composition.text().chars() {
            prefix.push(ch);
            if ime::columns(&prefix) as f32 > x {
                return Some(utf16);
            }
            utf16 += ch.len_utf16();
        }
        Some(utf16)
    }
    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composition.select(range);
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.composition.len())
    }
    fn text_input_editable_range(
        &mut self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        Some(0..self.composition.len())
    }
    fn text_input_configuration(
        &mut self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> TextInputConfiguration {
        TextInputConfiguration {
            autocorrect: false,
            suggestions: false,
            autocapitalize: Autocapitalize::None,
            ..Default::default()
        }
    }
}
fn mouse_button(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => None,
    }
}
impl Focusable for LabPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.direct_input || self.index == 3 {
            self.terminal_focus.clone()
        } else {
            self.input.read(cx).focus_handle(cx)
        }
    }
}
impl BasePanel for LabPanel {
    fn panel_name(&self) -> &'static str {
        layout::PANEL_NAMES[self.index]
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
}
impl Panel for LabPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title_text()
    }
}

impl Render for LabPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body: AnyElement = match &self.content {
            Content::Terminal { parser, .. } => {
                let screen = self.selection_screen.as_ref().unwrap_or_else(|| parser.screen());
                let entity = cx.entity().downgrade();
                let current = parser.screen().size();
                let width = terminal::cell_width(cx);
                let mouse_bounds = self.mouse_bounds.clone();
                let ime_view = cx.entity();
                let ime_focus = self.terminal_focus.clone();
                let ime_enabled = self.direct_input && self.pending_paste.is_none();
                let (cursor_row, cursor_col) = screen.cursor_position();
                div()
                    .id("terminal-screen")
                    .track_focus(&self.terminal_focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event, window, cx| this.mouse_down(event, window, cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|this, event, window, cx| this.mouse_down(event, window, cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event, window, cx| this.mouse_down(event, window, cx)),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_up(
                        MouseButton::Right,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Middle,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Right,
                        cx.listener(|this, event, _, cx| this.mouse_up(event, cx)),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        if this.selection.is_some_and(|s| s.dragging) {
                            if let Some(cell) = this.selection_cell(event.position, true) {
                                if let Some(selection) = &mut this.selection {
                                    selection.end = cell;
                                }
                                cx.notify();
                            }
                            cx.stop_propagation();
                            return;
                        }
                        this.mouse_report(
                            mouse::Event::Move,
                            event.position,
                            event.modifiers,
                            false,
                            cx,
                        );
                    }))
                    .on_scroll_wheel(cx.listener(|this, event, _, cx| this.mouse_wheel(event, cx)))
                    .on_key_down(cx.listener(|this, event, _, cx| this.terminal_key(event, cx)))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .bg(rgb(terminal::BACKGROUND))
                    .font_family("Cascadia Mono")
                    .text_size(px(terminal::FONT_SIZE))
                    .line_height(px(terminal::ROW_HEIGHT))
                    .children(terminal::render_cells(screen, width))
                    .children(
                        self.selection
                            .into_iter()
                            .flat_map(|selection| selection.ranges(screen))
                            .map(|(row, left, right)| {
                                div()
                                    .absolute()
                                    .left(px(left as f32 * width))
                                    .top(px(row as f32 * terminal::ROW_HEIGHT))
                                    .w(px((right - left + 1) as f32 * width))
                                    .h(px(terminal::ROW_HEIGHT))
                                    .bg(rgba(0x58a6ff55))
                            }),
                    )
                    .children((self.selection_screen.is_some() || screen.scrollback() > 0).then(|| {
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bg(rgb(0x161b22))
                            .text_color(rgb(terminal::FOREGROUND))
                            .child(if self.selection_screen.is_some() {
                                "선택 화면 고정 · 복사, 클릭 또는 입력으로 해제".to_string()
                            } else {
                                format!("이전 출력 {}행 · Ctrl+Shift+End: 최신 출력", screen.scrollback())
                            })
                    }))
                    .children(
                        (ime_enabled && self.composition.marked().is_some()).then(|| {
                            div()
                                .absolute()
                                .left(px(cursor_col as f32 * width))
                                .top(px(cursor_row as f32 * terminal::ROW_HEIGHT))
                                .h(px(terminal::ROW_HEIGHT))
                                .bg(rgb(terminal::BACKGROUND))
                                .text_color(rgb(terminal::FOREGROUND))
                                .underline()
                                .child(self.composition.text().to_owned())
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                *mouse_bounds.borrow_mut() = Some((bounds, width));
                                let cols = (f32::from(bounds.size.width) / width)
                                    .floor()
                                    .clamp(2., 300.)
                                    as u16;
                                let rows = (f32::from(bounds.size.height) / terminal::ROW_HEIGHT)
                                    .floor()
                                    .clamp(2., 150.)
                                    as u16;
                                if (rows, cols) != current {
                                    cx.defer(move |cx| {
                                        let _ = entity
                                            .update(cx, |panel, cx| panel.resize(cols, rows, cx));
                                    });
                                }
                            },
                            move |bounds, _, window, cx| {
                                if ime_enabled {
                                    window.handle_input(
                                        &ime_focus,
                                        ElementInputHandler::new(bounds, ime_view),
                                        cx,
                                    );
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .into_any_element()
            }
            Content::Ai {
                answer,
                base,
                model,
                embedded_model,
                models_refreshing,
                request,
                embedded,
            } => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(
                    Button::new("ai-backend")
                        .label(if *embedded {
                            "AI: 내장 mistral.rs"
                        } else {
                            "AI: 외부 서버"
                        })
                        .disabled(request.is_some() || !cfg!(feature = "embedded-ai"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Content::Ai { embedded, .. } = &mut this.content {
                                *embedded = !*embedded;
                                let enabled = *embedded;
                                this.status = if enabled {
                                    "내장 모델을 선택하고 질문을 입력하세요"
                                } else {
                                    "외부 서버 주소와 모델을 입력하세요"
                                }
                                .into();
                                if enabled {
                                    this.refresh_embedded_models(window, cx);
                                }
                                cx.notify();
                            }
                        })),
                )
                .when(!*embedded, |body| {
                    let generation = self.server_models_generation;
                    let models: Vec<AnyElement> = self.server_models.iter().enumerate().map(|(index, name)| {
                        let name = name.clone();
                        Button::new(("select-server-model", index)).label(name.clone()).on_click(cx.listener(move |this, _, window, cx| {
                            if this.server_models_generation != generation { return; }
                            if let Content::Ai { base, model, request, embedded, .. } = &this.content {
                                if *embedded || request.is_some() || base.read(cx).value().trim() != this.server_models_base {
                                    this.status = "서버 주소가 바뀌었습니다. 모델 목록을 다시 조회하세요".into(); cx.notify(); return;
                                }
                                model.update(cx, |input, cx| input.set_value(name.clone(), window, cx));
                                this.server_models.clear();
                                this.status = "서버 모델을 선택했습니다".into();
                                cx.notify();
                            }
                        })).into_any_element()
                    }).collect();
                    body.child(div().id("external-ai-settings").flex().flex_col().gap_2().min_h_0().max_h(px(140.)).overflow_y_scroll().child(Input::new(base)).child(Input::new(model)).child(
                        Button::new("import-lum-server")
                            .label("기존 LUM 서버 주소 불러오기")
                            .disabled(request.is_some())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(home) = dirs::home_dir() {
                                    this.import_external_address_from(
                                        &home.join(".lum_config.json"),
                                        window,
                                        cx,
                                    );
                                } else {
                                    this.status = "사용자 폴더를 찾을 수 없습니다".into();
                                    cx.notify();
                                }
                            })),
                    ).child(Button::new("list-server-models")
                        .label(if self.server_models_loading { "서버 모델 조회 중" } else { "서버 모델 조회" })
                        .disabled(request.is_some() || self.server_models_loading)
                        .on_click(cx.listener(|this, _, window, cx| this.refresh_server_models(window, cx))))
                    .when(!models.is_empty(), |body| body.child(div().id("server-model-list").flex().flex_col().children(models))))
                })
                .when(*embedded, |body| {
                    let bounds = self.embedded_model_bounds.clone();
                    let refresh_bounds = self.refresh_model_bounds.clone();
                    body.child(
                        div()
                            .w_full()
                            .on_prepaint(move |value, _, _| *bounds.borrow_mut() = Some(value))
                            .child(
                                Select::new(embedded_model)
                                    .disabled(request.is_some() || *models_refreshing)
                                    .placeholder("내장 모델 선택"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .on_prepaint(move |value, _, _| {
                                *refresh_bounds.borrow_mut() = Some(value)
                            })
                            .child(
                                Button::new("refresh-embedded-models")
                                    .label(if *models_refreshing {
                                        "모델 목록 확인 중"
                                    } else {
                                        "모델 목록 새로고침"
                                    })
                                    .disabled(request.is_some() || *models_refreshing)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_embedded_models(window, cx)
                                    })),
                            ),
                    )
                })
                .child(
                    div()
                        .id("ai-answer")
                        .flex_1()
                        .min_h(px(32.))
                        .min_w_0()
                        .w_full()
                        .on_prepaint({ let bounds = self.ai_answer_bounds.clone(); move |value, _, _| *bounds.borrow_mut() = Some(value) })
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .child(div().w_full().whitespace_normal().child(answer.clone())),
                )
                .child(
                    Button::new("cancel-ai")
                        .label("중단")
                        .disabled(request.is_none())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Content::Ai {
                                request, embedded, ..
                            } = &mut this.content
                            {
                                *request = None;
                                this.status = if *embedded {
                                    "취소 요청됨. 진행 중인 모델 로드는 완료 후 중지됩니다"
                                } else {
                                    "AI 요청 중단됨"
                                }
                                .into();
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Content::Inspector => {
                let metrics = self.metrics();
                let recent = recent_block_lines(&metrics);
                let buttons: Vec<AnyElement> = metrics
                    .terminals
                    .iter()
                    .flat_map(|(&terminal, state)| {
                        state.recent_blocks
                            .iter()
                            .enumerate()
                            .map(move |(index, summary)| (terminal, index, summary.clone()))
                    })
                    .map(|(terminal, index, summary)| {
                        let label = format!("터미널 {}: {}", terminal + 1, summary.display());
                        Button::new(("inspect-command-block", terminal * 5 + index))
                            .label(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inspected_block = Some((terminal, summary.clone()));
                                this.metrics.lock().unwrap().selected_block = Some((terminal, summary.clone()));
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect();
                let details = self.inspected_block.clone();
                let terminal_status: Vec<String> = metrics.terminals.iter().map(|(index, terminal)| format!("터미널 {} · PID {:?} · 수신 {} 바이트 · 블록 {} · {}", index + 1, terminal.pid, terminal.bytes, terminal.command_blocks, integration_label(terminal.powershell_integration))).collect();
                let history_generation = self.history_generation;
                let history_buttons: Vec<AnyElement> = self.history_lines.iter().enumerate().map(|(index, entry)| {
                    Button::new(("copy-lum-history", index)).label(entry.preview()).on_click(cx.listener(move |this, _, _, cx| {
                        if this.history_open && this.history_generation == history_generation {
                            if let Some(entry) = this.history_lines.get(index) {
                                cx.write_to_clipboard(ClipboardItem::new_string(entry.command.clone()));
                                this.status = "명령 원문을 복사했습니다. 여러 줄이 포함될 수 있습니다".into();
                                cx.notify();
                            }
                        }
                    })).into_any_element()
                }).collect();
                div().id("inspector-body").flex_1().min_h_0().min_w_0().w_full()
                    .overflow_y_scroll().overflow_x_hidden().whitespace_normal().flex().flex_col().gap_3()
                    .child("LUM GPUI Kit 실험")
                    .child(if crate::pty::powershell_integration_requested() {
                        "PowerShell 블록 통합 요청됨. 아래는 각 셸의 최근 신호입니다."
                    } else {
                        "PowerShell 블록 통합 꺼짐. 셸에서 직접 보낸 신호는 수집합니다."
                    })
                    .children(terminal_status)
                    .child(Button::new("toggle-lum-history").label(if self.history_open { "기존 명령 기록 닫기" } else { "기존 명령 기록 보기" }).on_click(cx.listener(|this, _, window, cx| {
                        if this.history_open {
                            this.history_open = false;
                            this.history_generation = this.history_generation.wrapping_add(1);
                            this.history_lines.clear();
                            this.history_status.clear();
                            cx.notify();
                        } else if let Some(home) = dirs::home_dir() {
                            this.open_history_from(home.join(".lum_history.json"), window, cx);
                        } else {
                            this.history_open = true;
                            this.history_status = "사용자 폴더를 찾을 수 없습니다".into();
                            cx.notify();
                        }
                    })))
                    .when(self.history_open, |body| body.child(self.history_status.clone()).child("항목을 누르면 명령 원문을 복사합니다. 여러 줄이 포함될 수 있습니다.").children(history_buttons))
                    .child("최근 커맨드 블록 (OSC 133 신호 기준)")
                    .when(recent.is_empty(), |body| body.child("수집된 블록 없음"))
                    .children(buttons)
                    .when_some(details, |body, (terminal, summary)| {
                        let (preview, preview_truncated) = block_output_preview(&summary.block);
                        body.child(format!("터미널 {} 블록 출력", terminal + 1))
                            .child("AI 패널에서 선택한 블록을 첨부할 수 있습니다. 블록을 닫아도 이미 첨부한 내용은 유지됩니다.")
                            .child(if preview.is_empty() { "출력 없음".to_string() } else { preview })
                            .when(preview_truncated, |body| body.child("화면에는 처음 4096자만 표시합니다."))
                            .when(summary.block.truncated, |body| body.child("출력이 수집 한도에서 잘렸습니다."))
                            .child(Button::new("copy-command-block-output").label("수집된 출력 복사").on_click(cx.listener(|this, _, _, cx| this.copy_inspected_block(cx))))
                            .child(Button::new("close-command-block").label("블록 닫기").on_click(cx.listener(|this, _, _, cx| { this.inspected_block = None; this.metrics.lock().unwrap().selected_block = None; cx.notify(); })))
                    })
                    .child(format!("AI 수신 청크: {}", metrics.ai_tokens))
                    .child(format!("네이티브 텍스트 전달: {} 바이트", metrics.native_text_bytes))
                    .child("탭을 끌어 이동·분할한 뒤 PID와 출력이 유지되는지 확인하세요.")
                    .child("ANSI 색상·문자 속성·대체 화면을 렌더링합니다. 직접 입력 모드는 방향키와 제어키를 PTY로 전달합니다.")
                    .child("직접 입력 모드에서 Ctrl+Shift+V로 붙여넣습니다. 다중 행은 확인 후 전달합니다.")
                    .child("출력을 드래그로 선택하고 Ctrl+Shift+C로 복사합니다. TUI 마우스 모드에서는 Shift+드래그를 사용합니다. 선택 중에는 화면이 고정됩니다.")
                    .child("휠로 이전 출력 1,000행을 탐색합니다. TUI 마우스 모드에서는 Shift+휠을 사용합니다. Ctrl+Shift+End로 최신 출력에 돌아옵니다.")
                    .child("TUI가 마우스 모드를 요청하면 클릭·드래그·휠을 전달합니다. 일반 셸에서는 보고하지 않습니다.")
                    .child("IME 조합은 밑줄로 표시합니다. 확정된 텍스트만 PTY로 전달합니다. 포커스 변경은 미확정 조합을 취소합니다.")
                    .child("AI는 외부 OpenAI 호환 서버를 사용할 수 있습니다. 내장 AI 기능을 포함한 빌드에서는 mistral.rs를 선택할 수 있습니다.")
                    .child(self.model_config_status.clone())
                    .child("배치만 복원하며 앱을 다시 시작하면 새 셸을 엽니다.").into_any_element()
            }
        };
        let terminal_controls = if matches!(self.content, Content::Terminal { .. }) {
            Some(
                Button::new("interrupt")
                    .ghost()
                    .label("Ctrl+C")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Content::Terminal {
                            session: Some(session),
                            ..
                        } = &mut this.content
                        {
                            if let Err(error) = session.write(&[3]) {
                                this.status = error.to_string();
                            }
                        }
                        cx.notify();
                    })),
            )
        } else {
            None
        };
        let controls = div()
            .id("panel-controls")
            .max_h(px(180.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .when(self.index == 2, |root| {
                let selected = self.metrics().selected_block.is_some();
                let busy = matches!(&self.content, Content::Ai { request: Some(_), .. });
                root.child(Button::new("attach-selected-block")
                    .label("선택한 터미널 블록 첨부")
                    .disabled(!selected || busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if matches!(&this.content, Content::Ai { request: Some(_), .. }) { return; }
                        this.attached_ai_block = this.metrics.lock().unwrap().selected_block.clone();
                        if this.attached_ai_block.is_some() {
                            this.status = "블록을 첨부했습니다. 질문 전송 전 내용을 확인하세요".into();
                        }
                        cx.notify();
                    })))
                .when_some(self.attached_ai_block.clone(), |root, (terminal, summary)| {
                    let (output, _) = block_output_preview(&summary.block);
                    let snippet: String = output.chars().take(200).collect();
                    root.child(format!("첨부: 터미널 {} · {}", terminal + 1, summary.command))
                        .child(format!("출력 미리보기: {snippet}"))
                        .child("질문 전송 시 출력 최대 4096자가 포함됩니다. 외부 서버 선택 시 서버로 전송됩니다.")
                        .child(Button::new("remove-attached-block").label("첨부 제거").on_click(cx.listener(|this, _, _, cx| {
                            this.attached_ai_block = None;
                            this.status = "터미널 블록 첨부를 제거했습니다".into();
                            cx.notify();
                        })))
                })
            })
            .when(self.index < 2, |root| {
                root.child(
                    Button::new("input-mode")
                        .ghost()
                        .disabled(self.pending_paste.is_some())
                        .label(if self.direct_input {
                            "명령 입력 모드로 전환"
                        } else {
                            "직접 입력 모드로 전환"
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.direct_input = !this.direct_input;
                            this.pending_paste = None;
                            this.composition.cancel();
                            this.mouse_reporter.reset();
                            this.wheel.reset();
                            this.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })),
                )
            })
            .when(self.index < 2 && self.direct_input, |root| {
                root.child(
                    Button::new("paste-terminal")
                        .ghost()
                        .disabled(self.pending_paste.is_some())
                        .label("붙여넣기 · Ctrl+Shift+V")
                        .on_click(cx.listener(|this, _, _, cx| this.paste_clipboard(cx))),
                )
            })
            .when_some(self.pending_paste.clone(), |root, text| {
                root.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_2()
                        .border_1()
                        .border_color(rgb(0xd29922))
                        .child("다중 행은 셸 명령을 실행할 수 있습니다. 내용을 확인하세요.")
                        .child(
                            div()
                                .id("paste-preview")
                                .max_h(px(120.))
                                .overflow_y_scroll()
                                .font_family("Cascadia Mono")
                                .children(
                                    text.replace("\r\n", "\n")
                                        .replace('\r', "\n")
                                        .split('\n')
                                        .map(|line| div().min_h(px(18.)).child(line.to_owned()))
                                        .collect::<Vec<_>>(),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    Button::new("approve-paste")
                                        .label("확인 후 붙여넣기")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(text) = this.pending_paste.take() {
                                                this.paste_text(text, true, cx);
                                            }
                                            this.terminal_focus.focus(window, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(Button::new("cancel-paste").ghost().label("취소").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.pending_paste = None;
                                        this.status = "붙여넣기를 취소했습니다".into();
                                        this.terminal_focus.focus(window, cx);
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.status.clone()),
            )
            .when(self.index < 3 && !self.direct_input, |root| {
                root.child(
                    div()
                        .flex()
                        .min_w_0()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&self.input)))
                        .children(terminal_controls),
                )
            });
        let body_bounds = self.body_bounds.clone();
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .bg(cx.theme().background)
            .when(self.index == 3, |root| {
                root.track_focus(&self.terminal_focus)
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_prepaint(move |bounds, _, _| *body_bounds.borrow_mut() = Some(bounds))
                    .child(body),
            )
            .child(controls)
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::{
        AiRequest, Content, EmbeddedModelChoice, LabPanel, Metrics, ai_prompt_with_block,
        embedded_model_choices, recent_block_lines, terminal,
    };
    use gpui_kit::component::select::SearchableVec;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
        TestAppContext, VisualTestContext, point, px, size,
    };
    use std::sync::{Arc, Mutex};

    #[test]
    fn terminal_metrics_keep_independent_ids_beyond_initial_pair() {
        let mut metrics = Metrics::default();
        metrics.terminals.entry(0).or_default().pid = Some(10);
        metrics.terminals.entry(1).or_default().pid = Some(20);
        metrics.terminals.entry(8).or_default().pid = Some(90);
        metrics.terminals.get_mut(&8).unwrap().bytes = 123;
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed(b"\x1b]133;C;example\x07output\x1b]133;D;0\x07");
        metrics.terminals.get_mut(&8).unwrap().recent_blocks = tracker.recent_summaries(1);
        assert_eq!(metrics.initial_pids(), [Some(10), Some(20)]);
        assert_eq!(metrics.initial_bytes(), [0, 0]);
        assert_eq!(recent_block_lines(&metrics), ["터미널 9: 성공 · example"]);
        metrics.terminals.remove(&8);
        assert_eq!(metrics.initial_pids(), [Some(10), Some(20)]);
    }

    #[gpui_kit::test]
    fn inspector_selection_reaches_ai_and_closing_keeps_attached_snapshot(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed("\x1b]133;C;example\x07실제 출력\x1b]133;D;1\x07".as_bytes());
        let summary = tracker.recent_summaries(1).pop().unwrap();
        let metrics = Arc::new(Mutex::new(Metrics::default()));
        metrics
            .lock()
            .unwrap()
            .terminals
            .entry(0)
            .or_default()
            .recent_blocks
            .push(summary);
        let inspector_metrics = metrics.clone();
        let inspector_window = cx.open_window(size(px(800.), px(700.)), move |window, cx| {
            LabPanel::new(3, inspector_metrics, window, cx)
        });
        let inspector = inspector_window.root(cx).unwrap();
        let ai_window = cx.open_window(size(px(800.), px(700.)), move |window, cx| {
            LabPanel::new(2, metrics, window, cx)
        });
        let ai = ai_window.root(cx).unwrap();
        let mut inspector_visual = VisualTestContext::from_window(inspector_window.into(), cx);
        inspector_visual.update(|window, cx| {
            window.render_frame(cx);
            window.click(("inspect-command-block", 0usize), cx);
        });
        assert!(inspector.read_with(&inspector_visual, |panel, _| {
            panel.metrics().selected_block.is_some()
        }));
        let mut ai_visual = VisualTestContext::from_window(ai_window.into(), cx);
        ai.update(&mut ai_visual, |panel, cx| panel.poll(cx));
        ai_visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("attach-selected-block", cx);
        });
        ai.read_with(&ai_visual, |panel, _| {
            let attached = panel
                .attached_ai_block
                .as_ref()
                .expect("선택한 블록이 첨부되지 않았습니다");
            assert_eq!(attached.1.block.output, "실제 출력");
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
        });
        inspector_visual.update(|window, cx| {
            window.render_frame(cx);
            window.scroll(
                ("inspect-command-block", 0usize),
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-600.))),
                cx,
            );
            window.render_frame(cx);
            window.click("close-command-block", cx);
        });
        assert!(inspector.read_with(&inspector_visual, |panel, _| {
            panel.metrics().selected_block.is_none()
        }));
        ai.update(&mut ai_visual, |panel, cx| panel.poll(cx));
        ai.read_with(&ai_visual, |panel, _| {
            assert!(panel.attached_ai_block.is_some());
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
        });
    }

    #[gpui_kit::test]
    fn selected_block_can_be_attached_and_removed_without_sending(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let mut tracker = crate::blocks::BlockTracker::default();
        let output = "한".repeat(4100);
        tracker.feed(format!("\x1b]133;C;echo test\x07{output}\x1b]133;D;1\x07").as_bytes());
        let summary = tracker.recent_summaries(1).pop().unwrap();
        let metrics = Arc::new(Mutex::new(Metrics::default()));
        metrics.lock().unwrap().selected_block = Some((0, summary.clone()));
        let window = cx.open_window(size(px(800.), px(700.)), move |window, cx| {
            LabPanel::new(2, metrics, window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel
                    .input
                    .update(cx, |input, cx| input.set_value("원인 설명", window, cx))
            })
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("attach-selected-block", cx);
        });
        panel.read_with(&visual, |panel, cx| {
            assert_eq!(panel.input.read(cx).value(), "원인 설명");
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
            let prompt = ai_prompt_with_block("원인 설명", panel.attached_ai_block.as_ref());
            assert!(prompt.starts_with("원인 설명\n\n[터미널 1"));
            assert!(prompt.contains("명령: echo test"));
            assert!(prompt.contains("[출력 일부만 포함]"));
            assert_eq!(prompt.chars().filter(|ch| *ch == '한').count(), 4096);
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.scroll(
                "attach-selected-block",
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-800.))),
                cx,
            );
            window.render_frame(cx);
            window.click("remove-attached-block", cx);
        });
        panel.read_with(&visual, |panel, cx| {
            assert!(panel.attached_ai_block.is_none());
            assert_eq!(panel.input.read(cx).value(), "원인 설명");
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
            assert_eq!(ai_prompt_with_block("원인 설명", None), "원인 설명");
        });
    }

    #[gpui_kit::test]
    fn ai_context_survives_error_and_clears_on_success(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed(b"\x1b]133;C;check\x07output\x1b]133;D;1\x07");
        let summary = tracker.recent_summaries(1).pop().unwrap();
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        panel.update(&mut visual, |panel, cx| {
            panel.attached_ai_block = Some((0, summary));
            if let Content::Ai { request, .. } = &mut panel.content {
                *request = Some(AiRequest::error_for_test("시험 오류"));
            }
            panel.poll(cx);
            assert!(panel.attached_ai_block.is_some());
            assert_eq!(panel.status, "시험 오류");
            if let Content::Ai { request, .. } = &mut panel.content {
                *request = Some(AiRequest::finished_for_test());
            }
            panel.poll(cx);
            assert!(panel.attached_ai_block.is_none());
            assert_eq!(panel.status, "AI 응답 완료");
        });
    }

    #[gpui_kit::test]
    fn attached_block_is_sent_only_when_question_is_submitted(cx: &mut TestAppContext) {
        use std::io::{BufRead, BufReader, Read, Write};
        cx.update(gpui_kit::init);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let prompt = value["messages"][0]["content"].as_str().unwrap();
            assert!(prompt.contains("왜 실패했나요?"));
            assert!(prompt.contains("명령: bad-command"));
            assert!(prompt.contains("출력:\n실패 내용"));
            let body = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed("\x1b]133;C;bad-command\x07실패 내용\x1b]133;D;1\x07".as_bytes());
        let summary = tracker.recent_summaries(1).pop().unwrap();
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.attached_ai_block = Some((0, summary));
                panel.input.update(cx, |input, cx| {
                    input.set_value("왜 실패했나요?", window, cx)
                });
                if let Content::Ai { base, model, .. } = &panel.content {
                    base.update(cx, |input, cx| {
                        input.set_value(format!("http://{address}/v1"), window, cx)
                    });
                    model.update(cx, |input, cx| input.set_value("test-model", window, cx));
                }
                panel.submit(window, cx);
            })
        });
        worker.join().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let finished = panel.update(&mut visual, |panel, cx| {
                panel.poll(cx);
                matches!(&panel.content, Content::Ai { request: None, .. })
            });
            if finished {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "AI 응답 시간 초과");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panel.read_with(&visual, |panel, _| {
            assert!(panel.attached_ai_block.is_none());
            assert_eq!(panel.status, "AI 응답 완료");
        });
    }

    #[gpui_kit::test]
    fn delayed_model_result_preserves_new_address_and_active_status(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let (pending, _, _sender) = AiRequest::pending_for_test();
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                if let Content::Ai { base, .. } = &panel.content {
                    base.update(cx, |input, cx| input.set_value("http://new/v1", window, cx));
                }
                panel.server_models_loading = true;
                panel.server_models_generation = 1;
                panel.finish_server_models_lookup(
                    1,
                    "http://old/v1".into(),
                    Ok(vec!["old-model".into()]),
                    cx,
                );
                assert!(!panel.server_models_loading);
                assert!(panel.server_models.is_empty());
                assert!(panel.status.contains("주소가 바뀌어"));
                if let Content::Ai {
                    request, embedded, ..
                } = &mut panel.content
                {
                    *request = Some(pending);
                    *embedded = true;
                }
                panel.status = "내장 모델 추론 중".into();
                panel.server_models_loading = true;
                panel.server_models_generation = 2;
                panel.finish_server_models_lookup(
                    2,
                    "http://old/v1".into(),
                    Ok(vec!["old-model".into()]),
                    cx,
                );
                assert!(!panel.server_models_loading);
                assert!(panel.server_models.is_empty());
                assert_eq!(panel.status, "내장 모델 추론 중");
                panel.server_models_loading = true;
                panel.server_models_generation = 3;
                panel.finish_server_models_lookup(
                    2,
                    "http://old/v1".into(),
                    Err("오래된 오류".into()),
                    cx,
                );
                assert!(panel.server_models_loading);
                assert_eq!(panel.status, "내장 모델 추론 중");
            })
        });
    }

    #[gpui_kit::test]
    fn external_ai_controls_fit_small_panel_with_model_list(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(320.), px(360.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        panel.update(&mut visual, |panel, cx| {
            panel.server_models = (0..20).map(|index| format!("model-{index}")).collect();
            cx.notify();
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            for id in ["cancel-ai"] {
                let bounds = window.find(id).bounds();
                assert!(
                    bounds.size.width > px(0.) && bounds.size.height > px(0.),
                    "{id} 크기 오류: {bounds:?}"
                );
                assert!(
                    bounds.origin.x >= px(0.)
                        && bounds.origin.y >= px(0.)
                        && bounds.origin.x + bounds.size.width <= px(321.)
                        && bounds.origin.y + bounds.size.height <= px(361.),
                    "{id} 창 밖: {bounds:?}"
                );
            }
        });
        let answer = panel.read_with(&visual, |panel, _| *panel.ai_answer_bounds.borrow());
        assert!(
            answer.is_some_and(|bounds| bounds.size.height >= px(32.)
                && bounds.origin.y + bounds.size.height <= px(361.)),
            "응답 영역 오류: {answer:?}"
        );
        visual.update(|window, cx| {
            window.scroll(
                "import-lum-server",
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-3000.))),
                cx,
            );
            window.render_frame(cx);
            assert!(
                window.try_find(("select-server-model", 19usize)).is_some(),
                "마지막 모델까지 스크롤할 수 없습니다"
            );
        });
    }

    #[gpui_kit::test]
    fn server_model_selection_rejects_stale_address(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(600.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                if let Content::Ai { base, .. } = &panel.content {
                    base.update(cx, |input, cx| {
                        input.set_value("http://localhost:8080/v1", window, cx)
                    });
                }
                panel.server_models_base = "http://localhost:8080/v1".into();
                panel.server_models = vec!["first".into(), "second".into()];
                cx.notify();
            })
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.scroll(
                "import-lum-server",
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-1000.))),
                cx,
            );
            window.render_frame(cx);
            window.click(("select-server-model", 1usize), cx);
        });
        panel.read_with(&visual, |panel, cx| {
            if let Content::Ai { model, .. } = &panel.content {
                assert_eq!(model.read(cx).value(), "second");
            }
            assert!(panel.server_models.is_empty());
        });
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                if let Content::Ai { base, .. } = &panel.content {
                    base.update(cx, |input, cx| {
                        input.set_value("http://localhost:9000/v1", window, cx)
                    });
                }
                panel.server_models = vec!["stale".into()];
                cx.notify();
            })
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.scroll(
                "import-lum-server",
                gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-1000.))),
                cx,
            );
            window.render_frame(cx);
            window.click(("select-server-model", 0usize), cx);
        });
        panel.read_with(&visual, |panel, cx| {
            if let Content::Ai { model, .. } = &panel.content {
                assert_eq!(model.read(cx).value(), "second");
            }
            assert!(panel.status.contains("주소가 바뀌었습니다"));
        });
    }

    #[gpui_kit::test]
    fn importing_external_address_preserves_model_and_handles_invalid_config(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        let path =
            std::env::temp_dir().join(format!("lum-import-server-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"xllm_base_url":"http://127.0.0.1:8080"}"#).unwrap();
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                if let Content::Ai { model, .. } = &panel.content {
                    model.update(cx, |input, cx| input.set_value("my-model", window, cx));
                }
                panel.import_external_address_from(&path, window, cx);
            })
        });
        panel.read_with(&visual, |panel, cx| {
            if let Content::Ai {
                base,
                model,
                request,
                ..
            } = &panel.content
            {
                assert_eq!(base.read(cx).value(), "http://127.0.0.1:8080/v1");
                assert_eq!(model.read(cx).value(), "my-model");
                assert!(request.is_none());
            } else {
                panic!("AI 패널이 아닙니다");
            }
        });
        std::fs::write(&path, r#"{"xllm_base_url":"http://user:pass@localhost"}"#).unwrap();
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.import_external_address_from(&path, window, cx)
            })
        });
        panel.read_with(&visual, |panel, cx| {
            if let Content::Ai { base, .. } = &panel.content {
                assert_eq!(base.read(cx).value(), "http://127.0.0.1:8080/v1");
                assert!(panel.status.contains("인증 정보"));
            }
        });
        std::fs::remove_file(path).unwrap();
    }

    #[gpui_kit::test]
    fn existing_history_is_opt_in_read_only_and_can_be_closed(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let path =
            std::env::temp_dir().join(format!("lum-history-panel-{}.json", std::process::id()));
        let data = r#"{"entries":[{"command":"시험\n명령  ","exit_code":0}]}"#;
        std::fs::write(&path, data).unwrap();
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(3, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        assert!(!panel.read_with(&visual, |panel, _| panel.history_open));
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.open_history_from(path.clone(), window, cx)
            })
        });
        visual.run_until_parked();
        panel.read_with(&visual, |panel, _| {
            assert_eq!(panel.history_lines[0].preview(), "종료 0 · 시험 명령  ");
            assert_eq!(panel.history_status, "최근 명령 기록 (읽기 전용)");
        });
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click(("copy-lum-history", 0usize), cx);
        });
        assert_eq!(
            visual
                .read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("시험\n명령  ")
        );
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("toggle-lum-history", cx);
        });
        panel.read_with(&visual, |panel, _| {
            assert!(!panel.history_open);
            assert!(panel.history_lines.is_empty());
        });
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.open_history_from(path.clone(), window, cx)
            });
            window.render_frame(cx);
            window.click("toggle-lum-history", cx);
        });
        visual.run_until_parked();
        panel.read_with(&visual, |panel, _| {
            assert!(!panel.history_open);
            assert!(panel.history_lines.is_empty());
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), data);
        std::fs::remove_file(path).unwrap();
    }

    #[gpui_kit::test]
    fn model_refresh_preserves_missing_selection_and_reports_errors(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let root = std::env::temp_dir().join(format!("lum-refresh-{}", std::process::id()));
        let folder = root.join("model");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("model.gguf");
        std::fs::write(&file, b"test").unwrap();
        let config = root.join("config.json");
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                if let Content::Ai { embedded, .. } = &mut panel.content {
                    *embedded = true;
                }
                panel.refresh_embedded_models_from(window, cx, config.clone(), root.clone());
            })
        });
        visual.run_until_parked();
        let selector = panel.read_with(&visual, |panel, _| match &panel.content {
            Content::Ai {
                embedded_model,
                models_refreshing,
                ..
            } => {
                assert!(!models_refreshing);
                embedded_model.clone()
            }
            _ => unreachable!(),
        });
        let selected = lum_model_key::ModelKey::Gguf {
            model_dir: folder.to_string_lossy().into_owned(),
            gguf_file: "model.gguf".into(),
        };
        visual.update(|window, cx| {
            selector.update(cx, |state, cx| {
                state.set_selected_value(&Some(selected.clone()), window, cx)
            })
        });
        assert_eq!(
            selector.read_with(&visual, |state, _| state.selected_value().cloned()),
            Some(Some(selected.clone()))
        );
        std::fs::remove_file(&file).unwrap();
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.refresh_embedded_models_from(window, cx, config.clone(), root.clone())
            })
        });
        visual.run_until_parked();
        assert_eq!(
            selector.read_with(&visual, |state, _| state.selected_value().cloned()),
            Some(Some(selected.clone()))
        );
        assert!(panel.read_with(&visual, |panel, _| panel.status.contains("사라졌습니다")));
        std::fs::write(&config, "{").unwrap();
        visual.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel.refresh_embedded_models_from(window, cx, config.clone(), root.clone())
            })
        });
        visual.run_until_parked();
        assert_eq!(
            selector.read_with(&visual, |state, _| state.selected_value().cloned()),
            Some(Some(selected))
        );
        assert!(panel.read_with(&visual, |panel, _| panel.status.contains("모델 목록 오류")));
        std::fs::remove_file(config).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn refresh_keeps_missing_model_selection_instead_of_falling_back() {
        let selected = lum_model_key::ModelKey::Gguf {
            model_dir: "missing-folder".into(),
            gguf_file: "model.gguf".into(),
        };
        let choices = embedded_model_choices(Vec::new(), Some(&selected));
        assert_eq!(choices.len(), 2);
        assert!(choices[1].label.contains("목록에서 사라짐"));
        assert_eq!(choices[1].key.as_ref(), Some(&selected));
        let present = embedded_model_choices(vec![selected.clone()], Some(&selected));
        assert_eq!(present.len(), 2);
        assert!(!present[1].label.contains("목록에서 사라짐"));
        let bf16 = lum_model_key::ModelKey::Isq {
            model_path: "bf16-folder".into(),
            isq_type: "Auto4".into(),
        };
        let choices = embedded_model_choices(Vec::new(), Some(&bf16));
        assert_eq!(choices.len(), 2);
        assert!(choices[1].label.contains("BF16 / Auto4"));
        assert!(choices[1].label.contains("목록에서 사라짐"));
        assert_eq!(choices[1].key.as_ref(), Some(&bf16));
    }

    #[gpui_kit::test]
    fn inspected_block_preview_and_copy_preserve_collected_output(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(3, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let text = format!("{}한글  \n", "x".repeat(4100));
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed(b"\x1b]133;C;check\x07");
        tracker.feed(text.as_bytes());
        tracker.feed(b"\x1b]133;D;0\x07");
        let summary = tracker.recent_summaries(1).pop().unwrap();
        let (preview, truncated) = super::block_output_preview(&summary.block);
        assert_eq!(preview.chars().count(), 4096);
        assert!(truncated);
        panel.update(&mut visual, |panel, cx| {
            panel.inspected_block = Some((0, summary));
            panel.copy_inspected_block(cx);
            assert_eq!(panel.status, "블록 출력을 복사했습니다");
        });
        assert_eq!(
            visual
                .read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some(text.as_str())
        );
    }

    #[gpui_kit::test]
    fn inspector_renders_long_block_details_in_small_window(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let metrics = Arc::new(Mutex::new(Metrics::default()));
        let mut tracker = crate::blocks::BlockTracker::default();
        tracker.feed(
            format!(
                "\x1b]133;C;{}\x07{}\x1b]133;D;0\x07",
                "한".repeat(180),
                "출력 ".repeat(2000)
            )
            .as_bytes(),
        );
        let summary = tracker.recent_summaries(1).pop().unwrap();
        metrics
            .lock()
            .unwrap()
            .terminals
            .entry(0)
            .or_default()
            .recent_blocks
            .push(summary.clone());
        let window = cx.open_window(size(px(640.), px(480.)), move |window, cx| {
            let mut panel = LabPanel::new(3, metrics, window, cx);
            panel.inspected_block = Some((0, summary));
            panel
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| window.render_frame(cx));
        visual.update(|window, cx| panel.read(cx).verify_viewport(window).unwrap());
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    fn shell_block_reaches_inspector_metrics(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let metrics = Arc::new(Mutex::new(Metrics::default()));
        let panel_metrics = metrics.clone();
        let window = cx.open_window(size(px(800.), px(500.)), move |window, cx| {
            LabPanel::new(0, panel_metrics, window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let mut session = crate::pty::PtySession::start().unwrap();
        session.write(b"[Console]::Write(([char]27)+']133;C;check'+([char]7)+'BLOCK_OK'+([char]27)+']133;D;0'+([char]7))\r").unwrap();
        panel.update(&mut visual, |panel, _| {
            if let Content::Terminal {
                session: target, ..
            } = &mut panel.content
            {
                *target = Some(session);
            }
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while std::time::Instant::now() < deadline {
            panel.update(&mut visual, |panel, cx| panel.poll(cx));
            let metrics = metrics.lock().unwrap().clone();
            if let Some(block) = metrics
                .terminals
                .get(&0)
                .and_then(|terminal| terminal.recent_blocks.first())
            {
                assert_eq!(metrics.terminals[&0].command_blocks, 1);
                assert_eq!(block.display(), "성공 · check");
                assert_eq!(recent_block_lines(&metrics), vec!["터미널 1: 성공 · check"]);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("시험용 셸 블록이 인스펙터로 전달되지 않았습니다");
    }

    #[gpui_kit::test]
    fn embedded_model_choice_keeps_session_selection(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let selector = panel.read_with(&visual, |panel, _| match &panel.content {
            Content::Ai { embedded_model, .. } => embedded_model.clone(),
            _ => unreachable!(),
        });
        let key = lum_model_key::ModelKey::Gguf {
            model_dir: "test-models".into(),
            gguf_file: "model.gguf".into(),
        };
        visual.update(|window, cx| {
            selector.update(cx, |selector, cx| {
                selector.set_items(
                    SearchableVec::new(vec![
                        EmbeddedModelChoice {
                            label: "저장 모델".into(),
                            key: None,
                        },
                        EmbeddedModelChoice {
                            label: "시험 모델".into(),
                            key: Some(key.clone()),
                        },
                    ]),
                    window,
                    cx,
                );
                selector.set_selected_value(&Some(key.clone()), window, cx);
            })
        });
        assert_eq!(
            selector.read_with(&visual, |selector, _| selector.selected_value().cloned()),
            Some(Some(key))
        );
    }

    #[gpui_kit::test]
    fn disconnected_ai_worker_reports_error_and_releases_request(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        panel.update(&mut visual, |panel, cx| {
            if let Content::Ai { request, .. } = &mut panel.content {
                *request = Some(AiRequest::disconnected_for_test());
            }
            panel.poll(cx);
            assert_eq!(panel.status, "AI 작업이 완료 응답 없이 종료됐습니다");
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
        });
    }

    #[gpui_kit::test]
    fn cancel_button_signals_worker_and_releases_request(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        for embedded_mode in [false, true] {
            let (pending, cancelled, _sender) = AiRequest::pending_for_test();
            panel.update(&mut visual, |panel, cx| {
                if let Content::Ai {
                    request, embedded, ..
                } = &mut panel.content
                {
                    *request = Some(pending);
                    *embedded = embedded_mode;
                }
                cx.notify();
            });
            visual.update(|window, cx| {
                window.render_frame(cx);
                window.click("cancel-ai", cx);
                window.render_frame(cx);
            });
            assert!(cancelled.load(std::sync::atomic::Ordering::Relaxed));
            panel.read_with(&visual, |panel, _| {
                assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
                assert!(panel.status.contains(if embedded_mode {
                    "모델 로드"
                } else {
                    "중단됨"
                }));
            });
        }
    }

    #[cfg(feature = "embedded-ai")]
    #[gpui_kit::test]
    #[ignore = "실제 로컬 모델과 GPU가 필요한 수동 실행 시험"]
    fn real_embedded_inference_cancel_button_and_restart(cx: &mut TestAppContext) {
        let model = std::env::var("LUM_GPUI_SMOKE_MODEL").expect("시험 모델 경로 필요");
        let model = lum_model_key::ModelKey::parse(&model).expect("시험 모델 경로 오류");
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        panel.update(&mut visual, |panel, cx| {
            if let Content::Ai {
                request, embedded, ..
            } = &mut panel.content
            {
                *embedded = true;
                *request = Some(AiRequest::start_embedded_with_selection(
                    "숫자 1부터 1000까지 차례로 적어 주세요.".into(),
                    Some(model.clone()),
                ));
            }
            cx.notify();
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        loop {
            let ready = panel.update(&mut visual, |panel, cx| {
                panel.poll(cx);
                match &panel.content {
                    Content::Ai {
                        request, answer, ..
                    } => {
                        assert!(request.is_some(), "첫 응답 전 작업 종료: {}", panel.status);
                        !answer.is_empty()
                    }
                    _ => unreachable!(),
                }
            });
            if ready {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "첫 응답 시간 초과");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.click("cancel-ai", cx);
        });
        panel.update(&mut visual, |panel, cx| {
            if let Content::Ai {
                request, answer, ..
            } = &mut panel.content
            {
                assert!(request.is_none());
                answer.clear();
                *request = Some(AiRequest::start_embedded_with_selection(
                    "한 단어로 인사해 주세요.".into(),
                    Some(model),
                ));
            }
            cx.notify();
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        loop {
            let done = panel.update(&mut visual, |panel, cx| {
                panel.poll(cx);
                match &panel.content {
                    Content::Ai {
                        request, answer, ..
                    } if request.is_none() => {
                        assert_eq!(panel.status, "AI 응답 완료");
                        assert!(!answer.is_empty());
                        true
                    }
                    Content::Ai { .. } => false,
                    _ => unreachable!(),
                }
            });
            if done {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "재추론 시간 초과");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[gpui_kit::test]
    fn ai_model_error_is_visible_and_releases_request(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            LabPanel::new(2, Arc::new(Mutex::new(Metrics::default())), window, cx)
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        panel.update(&mut visual, |panel, cx| {
            if let Content::Ai { request, .. } = &mut panel.content {
                *request = Some(AiRequest::error_for_test(
                    "저장된 GGUF 모델 파일을 찾을 수 없습니다",
                ));
            }
            panel.poll(cx);
            assert_eq!(panel.status, "저장된 GGUF 모델 파일을 찾을 수 없습니다");
            assert!(matches!(&panel.content, Content::Ai { request: None, .. }));
        });
    }

    #[gpui_kit::test]
    fn drag_selection_keeps_snapshot_when_output_changes(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.open_window(size(px(800.), px(500.)), |window, cx| {
            let mut panel = LabPanel::new(0, Arc::new(Mutex::new(Metrics::default())), window, cx);
            if let Content::Terminal { parser, .. } = &mut panel.content {
                parser.process("한글  끝".as_bytes());
            }
            panel
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| window.render_frame(cx));
        let (bounds, width) = panel.read_with(&visual, |panel, _| {
            panel
                .mouse_bounds
                .borrow()
                .as_ref()
                .cloned()
                .expect("터미널 배치")
        });
        panel.update(&mut visual, |panel, cx| {
            if let Content::Terminal { parser, .. } = &mut panel.content {
                let cols = (f32::from(bounds.size.width) / width)
                    .floor()
                    .clamp(2., 300.) as u16;
                let rows = (f32::from(bounds.size.height) / terminal::ROW_HEIGHT)
                    .floor()
                    .clamp(2., 150.) as u16;
                parser.set_size(rows, cols);
            }
            cx.notify();
        });
        visual.update(|window, cx| window.render_frame(cx));
        let start = bounds.origin + point(px(width * 0.5), px(terminal::ROW_HEIGHT * 0.5));
        let end = bounds.origin + point(px(width * 5.5), px(terminal::ROW_HEIGHT * 0.5));
        visual.update(|window, cx| {
            window.dispatch_event(
                MouseMoveEvent {
                    position: start,
                    pressed_button: None,
                    modifiers: Modifiers::default(),
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
            window.dispatch_event(
                MouseDownEvent {
                    position: start,
                    button: MouseButton::Left,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
        });
        assert!(
            panel.read_with(&visual, |panel, _| panel.selection.is_some()),
            "마우스 누름이 선택을 시작하지 못했습니다: {bounds:?}, {start:?}"
        );
        #[cfg(windows)]
        {
            let mut session = crate::pty::PtySession::start_selection_test_fixture().unwrap();
            session.write(b"Write-Output ('LUM_'+'NEW')\r").unwrap();
            panel.update(&mut visual, |panel, _| {
                if let Content::Terminal { session: slot, .. } = &mut panel.content {
                    *slot = Some(session);
                }
            });
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            loop {
                let received = panel.update(&mut visual, |panel, cx| {
                    panel.poll(cx);
                    assert!(panel.selection.is_some());
                    assert!(panel.selection_screen.as_ref().unwrap().contents().contains("한글  끝"));
                    matches!(&panel.content, Content::Terminal { parser, .. } if parser.screen().contents().contains("LUM_NEW"))
                });
                if received {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    panel.read_with(&visual, |panel, _| {
                        if let Content::Terminal { parser, .. } = &panel.content {
                            panic!(
                                "실제 PTY 출력 시간 초과: 상태={} 화면={:?}",
                                panel.status,
                                parser.screen().contents()
                            );
                        }
                    });
                    panic!("시험 터미널이 없습니다");
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        #[cfg(not(windows))]
        panel.update(&mut visual, |panel, cx| {
            if let Content::Terminal { parser, .. } = &mut panel.content {
                parser.process(b"\x1b[2J\x1b[HLUM_NEW");
            }
            assert!(
                panel
                    .selection_screen
                    .as_ref()
                    .unwrap()
                    .contents()
                    .contains("한글  끝")
            );
            cx.notify();
        });
        visual.update(|window, cx| {
            window.dispatch_event(
                MouseMoveEvent {
                    position: end,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Modifiers::default(),
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
            window.dispatch_event(
                MouseUpEvent {
                    position: end,
                    button: MouseButton::Left,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
        });
        assert!(
            panel.read_with(&visual, |panel, _| panel.selection.is_some()),
            "드래그가 선택을 만들지 못했습니다"
        );
        visual.update(|window, cx| window.press("ctrl-shift-c", cx));
        assert_eq!(
            visual
                .read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("한글  ")
        );
        panel.read_with(&visual, |panel, _| {
            assert!(panel.selection.is_none());
            assert!(panel.selection_screen.is_none());
            if let Content::Terminal { parser, .. } = &panel.content {
                assert!(parser.screen().contents().contains("LUM_NEW"));
            }
        });
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    fn first_click_on_frozen_view_does_not_reach_changed_tui(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let session = crate::pty::PtySession::start_selection_test_fixture().unwrap();
        let window = cx.open_window(size(px(800.), px(500.)), move |window, cx| {
            let mut panel = LabPanel::new(0, Arc::new(Mutex::new(Metrics::default())), window, cx);
            if let Content::Terminal { session: slot, .. } = &mut panel.content {
                *slot = Some(session);
            }
            panel.direct_input = true;
            panel
        });
        let panel = window.root(cx).unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|window, cx| window.render_frame(cx));
        visual.run_until_parked();
        panel.update(&mut visual, |panel, cx| {
            if let Content::Terminal { parser, .. } = &mut panel.content {
                parser.process(b"old view");
                panel.selection_screen = Some(parser.screen().clone());
                parser.process(b"\x1b[?1049h\x1b[?1000h\x1b[?1006h");
            }
            panel.selection = Some(terminal::Selection {
                anchor: (0, 0),
                end: (0, 2),
                dragging: false,
            });
            if let Content::Terminal { parser, .. } = &panel.content {
                let (rows, cols) = parser.screen().size();
                panel.resize(cols, rows, cx);
            }
            assert!(
                panel.selection_screen.is_some(),
                "동일 크기 조정으로 선택이 지워졌습니다"
            );
            cx.notify();
        });
        visual.update(|window, cx| window.render_frame(cx));
        let position = panel.read_with(&visual, |panel, _| {
            let (bounds, _) = panel.mouse_bounds.borrow().as_ref().cloned().unwrap();
            bounds.origin + point(px(5.), px(5.))
        });
        visual.update(|window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
        });
        panel.read_with(&visual, |panel, _| {
            assert!(panel.selection_screen.is_none());
            assert!(panel.selection.is_none());
            if let Content::Terminal {
                session: Some(session),
                parser,
                ..
            } = &panel.content
            {
                assert!(parser.screen().alternate_screen());
                assert_eq!(session.input_bytes(), 0);
            } else {
                panic!("시험 PTY가 없습니다");
            }
        });
    }
}
