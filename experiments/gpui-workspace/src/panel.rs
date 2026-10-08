use crate::{
    ai::{AiEvent, AiRequest},
    layout,
    pty::{PtyEvent, PtySession},
    terminal,
};
use gpui_kit::base::Disableable;
use gpui_kit::component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    dock::{BasePanel, Panel, PanelEvent},
    input::{Input, InputEvent, InputState},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default, Clone, PartialEq)]
pub struct Metrics {
    pub pids: [Option<u32>; 2],
    pub bytes: [usize; 2],
    pub ai_tokens: usize,
}

pub enum Content {
    Terminal {
        session: Option<PtySession>,
        parser: vt100::Parser,
        index: usize,
    },
    Ai {
        request: Option<AiRequest>,
        answer: String,
        base: Entity<InputState>,
        model: Entity<InputState>,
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
                let session = match PtySession::start() {
                    Ok(session) => {
                        metrics.lock().unwrap().pids[index] = session.pid();
                        status = format!("PTY PID {:?}", session.pid());
                        Some(session)
                    }
                    Err(error) => {
                        status = format!("PTY 시작 실패: {error:#}");
                        None
                    }
                };
                Content::Terminal {
                    session,
                    parser: vt100::Parser::new(24, 100, 1000),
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
                for (state, key) in [
                    (&base, "LUM_GPUI_AI_BASE_URL"),
                    (&model, "LUM_GPUI_AI_MODEL"),
                ] {
                    if let Ok(value) = std::env::var(key) {
                        state.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                status = "주소와 모델을 설정하면 실제 스트리밍 요청을 보냅니다".into();
                Content::Ai {
                    request: None,
                    answer: String::new(),
                    base,
                    model,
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
        Self {
            index,
            content,
            input,
            status,
            metrics,
            _subscriptions: vec![subscription],
            _poll: poll,
            last_metrics: Metrics::default(),
            terminal_focus: cx.focus_handle(),
            direct_input: false,
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics.lock().unwrap().clone()
    }

    fn terminal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.direct_input {
            return;
        }
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            if let Some(bytes) =
                terminal::encode_key(&event.keystroke, parser.screen().application_cursor())
            {
                if let Err(error) = session.write(&bytes) {
                    self.status = format!("입력 실패: {error:#}");
                }
                cx.stop_propagation();
                cx.notify();
            }
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if text.is_empty() {
            return;
        }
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
            } => {
                if request.is_some() {
                    return;
                }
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
                            self.metrics.lock().unwrap().bytes[*index] += data.len();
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
                let mut finished = false;
                if let Some(active) = request {
                    for _ in 0..64 {
                        let Ok(event) = active.events.try_recv() else {
                            break;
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
                                finished = true;
                            }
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

    fn resize(&mut self, cols: u16, rows: u16, cx: &mut Context<Self>) {
        if let Content::Terminal {
            session: Some(session),
            parser,
            ..
        } = &mut self.content
        {
            if parser.screen().size() != (rows, cols) {
                match session.resize(cols, rows) {
                    Ok(()) => parser.set_size(rows, cols),
                    Err(error) => self.status = format!("PTY 크기 변경 실패: {error:#}"),
                }
                cx.notify();
            }
        }
    }

    fn title_text(&self) -> &'static str {
        ["터미널 1", "터미널 2", "AI 스트림", "인스펙터"][self.index]
    }
}

impl EventEmitter<PanelEvent> for LabPanel {}
impl Focusable for LabPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.direct_input {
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
                let entity = cx.entity().downgrade();
                let current = parser.screen().size();
                let width = terminal::cell_width(cx);
                div()
                    .id("terminal-screen")
                    .track_focus(&self.terminal_focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            if this.direct_input {
                                this.terminal_focus.focus(window, cx);
                            }
                        }),
                    )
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
                    .children(terminal::render_cells(parser.screen(), width))
                    .child(
                        canvas(
                            move |bounds, _, cx| {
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
                            |_, _, _, _| {},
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
                request,
            } => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .child(Input::new(base))
                .child(Input::new(model))
                .child(
                    div()
                        .id("ai-answer")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(answer.clone()),
                )
                .child(
                    Button::new("cancel-ai")
                        .label("중단")
                        .disabled(request.is_none())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Content::Ai { request, .. } = &mut this.content {
                                *request = None;
                            }
                            this.status = "AI 요청 중단됨".into();
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Content::Inspector => {
                let metrics = self.metrics.lock().unwrap();
                div().id("inspector-body").flex_1().overflow_y_scroll().flex().flex_col().gap_3()
                    .child("LUM GPUI Kit 실험")
                    .child(format!("셸 PID: {:?} / {:?}", metrics.pids[0], metrics.pids[1]))
                    .child(format!("수신 바이트: {} / {}", metrics.bytes[0], metrics.bytes[1]))
                    .child(format!("AI 수신 청크: {}", metrics.ai_tokens))
                    .child("탭을 끌어 이동·분할한 뒤 PID와 출력이 유지되는지 확인하세요.")
                    .child("ANSI 색상·문자 속성·대체 화면을 렌더링합니다. 직접 입력 모드는 방향키와 제어키를 PTY로 전달합니다.")
                    .child("직접 입력 모드의 IME·붙여넣기·마우스 보고는 아직 지원하지 않습니다. 한글 명령은 명령 입력창을 사용하세요.")
                    .child("AI는 지정한 OpenAI 호환 서버를 호출합니다. 임베디드 mistral.rs 연결은 아직 포함되지 않았습니다.")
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
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .bg(cx.theme().background)
            .child(body)
            .when(self.index < 2, |root| {
                root.child(
                    Button::new("input-mode")
                        .ghost()
                        .label(if self.direct_input {
                            "명령 입력 모드로 전환"
                        } else {
                            "직접 입력 모드로 전환"
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.direct_input = !this.direct_input;
                            this.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })),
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
                        .gap_2()
                        .child(Input::new(&self.input))
                        .children(terminal_controls),
                )
            })
    }
}
