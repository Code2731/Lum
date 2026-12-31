// MCP (Model Context Protocol) 서버 관리 + stdio 핸드셰이크
// 프로토콜: initialize → initialized(notification) → tools/list / tools/call
// 서버 목록은 ~/.lum_mcp.json 에 영속.

use crate::platform;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

const CONFIG_FILE: &str = ".lum_mcp.json";
const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const HANDSHAKE_TIMEOUT_MS: u64 = 5000;
const CALL_TIMEOUT_MS: u64 = 30000;
const INSTALL_VERIFY_TIMEOUT_MS: u64 = 45000;
/// MCP 응답 한 줄 상한 — 악성/버그 서버가 newline 없이 무한 데이터를 보내는 것 방지.
const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
/// stderr에서 보관할 최근 줄 수 (오류 메시지에 첨부).
const STDERR_TAIL_LINES: usize = 20;
/// stderr 한 줄 상한 — 악성 서버가 개행 없이 대용량 출력을 보내는 것 방지.
const MAX_STDERR_LINE_BYTES: usize = 16 * 1024;

// ─── Config ───────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct McpServerSpec {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct McpRecommendedServer {
    pub name: String,
    pub title: String,
    pub command: String,
    pub args: Vec<String>,
    pub description: String,
    #[serde(default)]
    pub env_required: Vec<String>,
    #[serde(default)]
    pub env_optional: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct McpInstallRecommendedResult {
    pub installed: McpServerSpec,
    pub tool_count: usize,
    #[serde(default)]
    pub tools_preview: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct McpConfig {
    #[serde(default)]
    pub servers: Vec<McpServerSpec>,
}

/// MCP 설정도 여러 Tauri 커맨드가 read-modify-write하므로 직렬화한다.
static MCP_CONFIG_LOCK: Mutex<()> = Mutex::new(());

fn config_lock() -> std::sync::MutexGuard<'static, ()> {
    MCP_CONFIG_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

fn config_path() -> PathBuf {
    platform::home_dir().join(CONFIG_FILE)
}

fn load_config() -> McpConfig {
    match crate::fs_atomic::read_text_limited(&config_path(), 4 * 1024 * 1024) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => McpConfig::default(),
    }
}

fn save_config(cfg: &McpConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    crate::fs_atomic::atomic_write_str(&config_path(), &json).map_err(|e| e.to_string())
}

fn find_server_spec(name: &str) -> Result<McpServerSpec, String> {
    load_config()
        .servers
        .into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| format!("등록되지 않은 서버: {}", name))
}

/// Phase 121: ReAct 에이전트 등 외부 모듈이 활성 서버 목록을 조회.
pub fn list_enabled_servers() -> Vec<McpServerSpec> {
    load_config()
        .servers
        .into_iter()
        .filter(|s| s.enabled)
        .collect()
}

async fn command_exists(command: &str) -> bool {
    let mut cmd = tokio::process::Command::new(command);
    cmd.arg("--version");
    crate::process_io::output_capped_tokio(
        &mut cmd,
        64 * 1024,
        64 * 1024,
        Some(std::time::Duration::from_secs(5)),
    )
    .await
    .is_ok()
}

fn recommended_servers_catalog() -> Vec<McpRecommendedServer> {
    let home = platform::home_dir().to_string_lossy().to_string();
    vec![
        McpRecommendedServer {
            name: "github".into(),
            title: "GitHub".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "@modelcontextprotocol/server-github".into()],
            description: "GitHub 이슈/PR/리포지토리 작업".into(),
            env_required: vec!["GITHUB_PERSONAL_ACCESS_TOKEN".into()],
            env_optional: vec!["GITHUB_HOST".into()],
            note: Some("비공개 저장소 접근은 PAT(repo scope) 필요".into()),
        },
        McpRecommendedServer {
            name: "filesystem".into(),
            title: "Filesystem".into(),
            command: "npx".into(),
            args: vec![
                "-y".into(),
                "@modelcontextprotocol/server-filesystem".into(),
                home.clone(),
            ],
            description: "로컬 파일 시스템 읽기/쓰기".into(),
            env_required: vec![],
            env_optional: vec![],
            note: Some("기본 허용 경로: 홈 디렉터리".into()),
        },
        McpRecommendedServer {
            name: "git".into(),
            title: "Git".into(),
            command: "uvx".into(),
            args: vec!["mcp-server-git".into(), "--repository".into(), home.clone()],
            description: "Git 상태/로그/브랜치/변경 조회".into(),
            env_required: vec![],
            env_optional: vec![],
            note: Some("기본 대상 저장소: 홈 디렉터리".into()),
        },
        McpRecommendedServer {
            name: "context7".into(),
            title: "Context7".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "@upstash/context7-mcp".into()],
            description: "최신 라이브러리 문서 검색".into(),
            env_required: vec![],
            env_optional: vec!["CONTEXT7_API_KEY".into()],
            note: Some("API 키 없이도 동작하지만 rate limit이 낮음".into()),
        },
        McpRecommendedServer {
            name: "playwright".into(),
            title: "Playwright".into(),
            command: "npx".into(),
            args: vec!["@playwright/mcp@latest".into()],
            description: "브라우저 자동화/스크린샷/DOM 상호작용".into(),
            env_required: vec![],
            env_optional: vec![],
            note: Some("Node.js 18+ 필요".into()),
        },
        McpRecommendedServer {
            name: "postgres".into(),
            title: "Postgres".into(),
            command: "uvx".into(),
            args: vec![
                "postgres-mcp-server".into(),
                "postgresql://localhost/postgres".into(),
            ],
            description: "PostgreSQL 스키마/쿼리 조회".into(),
            env_required: vec!["DATABASE_URL".into()],
            env_optional: vec![],
            note: Some("DATABASE_URL 예: postgresql://user:pass@host:5432/db".into()),
        },
        McpRecommendedServer {
            name: "fetch".into(),
            title: "Fetch".into(),
            command: "uvx".into(),
            args: vec!["mcp-server-fetch".into()],
            description: "웹 페이지 fetch 후 markdown 추출".into(),
            env_required: vec![],
            env_optional: vec![],
            note: Some("내부망 URL 접근 가능 — 신뢰 도메인에서만 사용 권장".into()),
        },
    ]
}

fn find_recommended_server(name: &str) -> Option<McpRecommendedServer> {
    recommended_servers_catalog()
        .into_iter()
        .find(|s| s.name == name)
}

fn validate_required_env(required: &[String], env: &HashMap<String, String>) -> Result<(), String> {
    for key in required {
        let ok = env.get(key).map(|v| !v.trim().is_empty()).unwrap_or(false);
        if !ok {
            return Err(format!("필수 환경 변수가 비어있습니다: {}", key));
        }
    }
    Ok(())
}

// ─── 런타임 상태 ─────────────────────────────────────────────────────────────

pub struct McpProcess {
    child: Child,
    stdin: std::process::ChildStdin,
    /// stdout 리더 스레드가 보내는 줄 단위 채널 — `recv_timeout`으로 실제 타임아웃 강제.
    rx: Receiver<Result<String, String>>,
    stderr_tail: Arc<Mutex<Vec<String>>>,
    initialized: bool,
    next_id: AtomicU64,
}

impl Drop for McpProcess {
    fn drop(&mut self) {
        // std::process::Child의 Drop은 kill하지 않는다 — 핸드셰이크 실패/경쟁 패자
        // 프로세스가 orphan으로 누적되지 않게 명시적으로 정리.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl McpProcess {
    fn next_request_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    fn stderr_suffix(&self) -> String {
        let tail = self
            .stderr_tail
            .lock()
            .map(|buf| buf.join("\n"))
            .unwrap_or_default();
        if tail.trim().is_empty() {
            String::new()
        } else {
            format!("\n[stderr]\n{tail}")
        }
    }
}

/// 서버별로 inner Mutex를 둬서 한 서버 I/O가 다른 서버 호출을 막지 않게 함.
/// outer Mutex는 insert/remove만 보호.
pub struct McpState {
    pub servers: Arc<Mutex<HashMap<String, Arc<Mutex<McpProcess>>>>>,
}

// ─── JSON-RPC 헬퍼 ───────────────────────────────────────────────────────────

fn send_line<W: Write>(writer: &mut W, msg: &Value) -> Result<(), String> {
    let line = serde_json::to_string(msg).map_err(|e| e.to_string())? + "\n";
    writer
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())
}

fn rpc_request(
    process: &mut McpProcess,
    method: &str,
    params: Value,
    timeout_ms: u64,
) -> Result<Value, String> {
    let id = process.next_request_id();
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    });
    send_line(&mut process.stdin, &req)?;
    read_response_with_timeout(process, id, timeout_ms)
}

fn rpc_notify(process: &mut McpProcess, method: &str, params: Value) -> Result<(), String> {
    let msg = json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    });
    send_line(&mut process.stdin, &msg)
}

/// 주어진 id의 응답만 반환. 다른 id·notification은 스킵. 타임아웃 경과 시 에러.
/// 줄 읽기는 별도 스레드가 담당하므로 newline 없이 멈춘 서버도 실제로 타임아웃된다.
fn read_response_with_timeout(
    process: &mut McpProcess,
    target_id: u64,
    timeout_ms: u64,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(format!(
                "MCP 응답 타임아웃 ({} ms){}",
                timeout_ms,
                process.stderr_suffix()
            ));
        }
        match process.rx.recv_timeout(deadline - now) {
            Ok(Ok(line)) => {
                if let Some(result) = match_response(line.trim(), target_id) {
                    return result;
                }
            }
            Ok(Err(e)) => return Err(format!("{e}{}", process.stderr_suffix())),
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "MCP 응답 타임아웃 ({} ms){}",
                    timeout_ms,
                    process.stderr_suffix()
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "MCP 서버가 stdout을 닫음 (프로세스 종료){}",
                    process.stderr_suffix()
                ));
            }
        }
    }
}

/// 한 줄을 파싱해 target_id와 매칭되는 응답이면 Some(Ok/Err), 아니면 None(skip).
fn match_response(line: &str, target_id: u64) -> Option<Result<Value, String>> {
    if line.is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let id = v.get("id")?.as_u64()?;
    if id != target_id {
        return None;
    }
    if let Some(err) = v.get("error") {
        return Some(Err(format!("MCP 에러: {}", err)));
    }
    Some(Ok(v.get("result").cloned().unwrap_or(Value::Null)))
}

// ─── 서버 수명 관리 ───────────────────────────────────────────────────────────

/// newline까지 읽되 `cap` 바이트를 넘으면 에러. 무제한 `read_line` 메모리 고갈 방지.
pub fn read_line_capped<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    cap: usize,
) -> std::io::Result<usize> {
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        let newline = buf.iter().position(|&b| b == b'\n');
        let take = newline.map(|p| p + 1).unwrap_or(buf.len());
        if bytes.len() + take > cap {
            reader.consume(take);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("MCP 응답 한 줄이 {cap} bytes를 초과했습니다"),
            ));
        }
        bytes.extend_from_slice(&buf[..take]);
        reader.consume(take);
        if newline.is_some() {
            break;
        }
    }
    *out = String::from_utf8_lossy(&bytes).into_owned();
    Ok(bytes.len())
}

fn spawn_server(spec: &McpServerSpec) -> Result<McpProcess, String> {
    let mut cmd = Command::new(&spec.command);
    cmd.args(&spec.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    // Windows: 자식 프로세스가 별도 콘솔 창 띄우지 않도록
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("MCP 서버 '{}' spawn 실패: {}", spec.name, e))?;
    let stdin = child.stdin.take().ok_or("stdin 없음")?;
    let stdout = child.stdout.take().ok_or("stdout 없음")?;
    let stderr = child.stderr.take();

    // stdout 리더 스레드 — 요청 타임아웃이 실효를 가지려면 읽기를 분리해야 한다.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = String::new();
            match read_line_capped(&mut reader, &mut line, MAX_LINE_BYTES) {
                Ok(0) => {
                    let _ = tx.send(Err("MCP 서버가 stdout을 닫음 (프로세스 종료)".into()));
                    break;
                }
                Ok(_) => {
                    if tx.send(Ok(line)).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("MCP stdout 읽기 실패: {e}")));
                    break;
                }
            }
        }
    });

    // stderr 최근 N줄 보관 — 이전에는 null로 버려 디버깅이 불가능했다.
    let stderr_tail = Arc::new(Mutex::new(Vec::<String>::new()));
    if let Some(stderr) = stderr {
        let tail = Arc::clone(&stderr_tail);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            loop {
                let mut line = String::new();
                match read_line_capped(&mut reader, &mut line, MAX_STDERR_LINE_BYTES) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = line.trim_end_matches(['\r', '\n']).to_string();
                        if let Ok(mut buf) = tail.lock() {
                            buf.push(line);
                            if buf.len() > STDERR_TAIL_LINES {
                                let keep = buf.len() - STDERR_TAIL_LINES;
                                buf.drain(0..keep);
                            }
                        }
                    }
                }
            }
        });
    }

    Ok(McpProcess {
        child,
        stdin,
        rx,
        stderr_tail,
        initialized: false,
        next_id: AtomicU64::new(1),
    })
}

fn ensure_initialized(process: &mut McpProcess) -> Result<(), String> {
    if process.initialized {
        return Ok(());
    }
    let params = json!({
        "protocolVersion": MCP_PROTOCOL_VERSION,
        "capabilities": { "tools": {} },
        "clientInfo": { "name": "LUM Terminal", "version": env!("CARGO_PKG_VERSION") },
    });
    let _ = rpc_request(process, "initialize", params, HANDSHAKE_TIMEOUT_MS)?;
    rpc_notify(process, "notifications/initialized", json!({}))?;
    process.initialized = true;
    Ok(())
}

/// 서버 핸들을 얻는다. 없으면 spawn + 핸드셰이크, 있으면 기존 Arc<Mutex<...>> 반환.
/// outer HashMap 락은 insert 동안만 잡고, I/O는 caller가 inner Mutex 잡아 진행.
fn acquire_server(
    state: &McpState,
    spec: &McpServerSpec,
) -> Result<Arc<Mutex<McpProcess>>, String> {
    {
        let servers = state
            .servers
            .lock()
            .map_err(|_| "servers lock 오류".to_string())?;
        if let Some(arc) = servers.get(&spec.name) {
            return Ok(Arc::clone(arc));
        }
    }
    // 새로 spawn — outer 락 밖에서 비용 큰 작업 수행 후 락 재획득해 insert
    let mut proc = spawn_server(spec)?;
    if let Err(e) = ensure_initialized(&mut proc) {
        // Drop이 kill하지만, orphan 누적을 막기 위해 명시적으로도 정리한다.
        let _ = proc.child.kill();
        let _ = proc.child.wait();
        return Err(e);
    }
    let arc = Arc::new(Mutex::new(proc));
    let mut servers = state
        .servers
        .lock()
        .map_err(|_| "servers lock 오류".to_string())?;
    // 경쟁: 다른 스레드가 이미 넣었다면 그걸 반환, spawn한 건 drop → kill
    if let Some(existing) = servers.get(&spec.name) {
        return Ok(Arc::clone(existing));
    }
    servers.insert(spec.name.clone(), Arc::clone(&arc));
    Ok(arc)
}

fn stop_server_by_name(state: &McpState, name: &str) {
    let Ok(mut servers) = state.servers.lock() else {
        return;
    };
    if let Some(arc) = servers.remove(name) {
        drop(servers); // outer 락 빠르게 해제
        if let Ok(mut proc) = arc.lock() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    }
}

// ─── Tauri 커맨드: 설정 ──────────────────────────────────────────────────────

#[tauri::command]
pub fn list_mcp_servers() -> Vec<McpServerSpec> {
    load_config().servers
}

#[tauri::command]
pub fn save_mcp_server(spec: McpServerSpec) -> Result<(), String> {
    if spec.name.trim().is_empty() {
        return Err("서버 이름이 필요합니다".into());
    }
    let _guard = config_lock();
    let mut cfg = load_config();
    if let Some(idx) = cfg.servers.iter().position(|s| s.name == spec.name) {
        cfg.servers[idx] = spec;
    } else {
        cfg.servers.push(spec);
    }
    save_config(&cfg)
}

#[tauri::command]
pub fn delete_mcp_server(name: String, state: tauri::State<'_, McpState>) -> Result<(), String> {
    stop_server_by_name(&state, &name);
    let _guard = config_lock();
    let mut cfg = load_config();
    cfg.servers.retain(|s| s.name != name);
    save_config(&cfg)
}

#[tauri::command]
pub fn mcp_stop_server(name: String, state: tauri::State<'_, McpState>) -> Result<(), String> {
    stop_server_by_name(&state, &name);
    Ok(())
}

// ─── Tauri 커맨드: RPC ───────────────────────────────────────────────────────

#[tauri::command]
pub async fn mcp_list_tools(
    server_name: String,
    state: tauri::State<'_, McpState>,
) -> Result<Value, String> {
    let spec = find_server_spec(&server_name)?;
    let arc = acquire_server(&state, &spec)?;
    let mut proc = arc.lock().map_err(|_| "process lock 오류".to_string())?;
    rpc_request(&mut proc, "tools/list", json!({}), CALL_TIMEOUT_MS)
}

#[tauri::command]
pub async fn mcp_call_tool(
    server_name: String,
    tool_name: String,
    arguments: Value,
    state: tauri::State<'_, McpState>,
) -> Result<Value, String> {
    let spec = find_server_spec(&server_name)?;
    let arc = acquire_server(&state, &spec)?;
    let mut proc = arc.lock().map_err(|_| "process lock 오류".to_string())?;
    let params = json!({ "name": tool_name, "arguments": arguments });
    rpc_request(&mut proc, "tools/call", params, CALL_TIMEOUT_MS)
}

/// Phase 131: 원클릭 설치 가능한 추천 MCP 서버 목록.
#[tauri::command]
pub fn mcp_recommended_servers() -> Vec<McpRecommendedServer> {
    recommended_servers_catalog()
}

/// Phase 131: 추천 서버 1개 설치(설정 저장 + 즉시 enable + tools/list 핸드셰이크 검증).
/// env는 토큰/연결문자열 같은 사용자 입력값을 전달.
#[tauri::command]
pub async fn mcp_install_recommended(
    name: String,
    env: Option<HashMap<String, String>>,
    state: tauri::State<'_, McpState>,
) -> Result<McpInstallRecommendedResult, String> {
    let rec =
        find_recommended_server(&name).ok_or_else(|| format!("알 수 없는 추천 서버: {}", name))?;

    if !command_exists(&rec.command).await {
        return Err(format!(
            "실행 파일을 찾을 수 없습니다: {} (PATH를 확인하세요)",
            rec.command
        ));
    }

    let provided_env = env.unwrap_or_default();
    validate_required_env(&rec.env_required, &provided_env)?;
    let clean_env: HashMap<String, String> = provided_env
        .into_iter()
        .filter_map(|(k, v)| {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            if key.is_empty() || val.is_empty() {
                None
            } else {
                Some((key, val))
            }
        })
        .collect();

    let spec = McpServerSpec {
        name: rec.name.clone(),
        command: rec.command.clone(),
        args: rec.args.clone(),
        env: clean_env,
        enabled: true,
        description: Some(rec.description.clone()),
    };

    {
        let _guard = config_lock();
        let mut cfg = load_config();
        if let Some(idx) = cfg.servers.iter().position(|s| s.name == spec.name) {
            cfg.servers[idx] = spec.clone();
        } else {
            cfg.servers.push(spec.clone());
        }
        save_config(&cfg)?;
    }

    // 이미 떠 있는 동일 서버가 있으면 새 설정으로 재기동되게 먼저 정리.
    stop_server_by_name(&state, &spec.name);

    let arc = acquire_server(&state, &spec)?;
    let mut proc = arc.lock().map_err(|_| "process lock 오류".to_string())?;
    let tools = rpc_request(
        &mut proc,
        "tools/list",
        json!({}),
        INSTALL_VERIFY_TIMEOUT_MS,
    )?;
    let tool_list = tools
        .get("tools")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if tool_list.is_empty() {
        return Err("서버는 시작됐지만 tools/list 결과가 비어있습니다.".into());
    }

    let tools_preview = tool_list
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
        .take(5)
        .map(|s| s.to_string())
        .collect::<Vec<_>>();

    Ok(McpInstallRecommendedResult {
        installed: spec,
        tool_count: tool_list.len(),
        tools_preview,
    })
}

/// 공식 MCP 서버들을 기본 비활성으로 등록
#[tauri::command]
pub fn mcp_install_presets() -> Result<Vec<McpServerSpec>, String> {
    let home = platform::home_dir().to_string_lossy().to_string();
    let presets = vec![
        McpServerSpec {
            name: "filesystem".into(),
            command: "npx".into(),
            args: vec![
                "-y".into(),
                "@modelcontextprotocol/server-filesystem".into(),
                home,
            ],
            env: HashMap::new(),
            enabled: false,
            description: Some("로컬 파일 읽기/쓰기 (홈 디렉토리 접근)".into()),
        },
        McpServerSpec {
            name: "playwright".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "@playwright/mcp@latest".into()],
            env: HashMap::new(),
            enabled: false,
            description: Some("브라우저 자동화 · 스크린샷 · 접근성 트리".into()),
        },
        McpServerSpec {
            name: "git".into(),
            command: "uvx".into(),
            args: vec!["mcp-server-git".into()],
            env: HashMap::new(),
            enabled: false,
            description: Some("Git 저장소 조회·diff·blame".into()),
        },
    ];

    let _guard = config_lock();
    let mut cfg = load_config();
    for p in &presets {
        if !cfg.servers.iter().any(|s| s.name == p.name) {
            cfg.servers.push(p.clone());
        }
    }
    save_config(&cfg)?;
    Ok(cfg.servers)
}

#[tauri::command]
pub fn list_internal_tools() -> Vec<serde_json::Value> {
    vec![] // 레거시 스텁 — 실제 툴은 MCP 서버 tools/list로 조회
}

/// AI에게 주입할 시스템 프롬프트 — 활성화된 서버의 툴 목록 + 호출 포맷 지시.
/// 서버 시작/초기화는 안 함 (빠른 호출). 캐시된 tools만 사용.
/// 활성 서버가 없으면 빈 문자열 반환 — 프롬프트 오염 방지.
#[tauri::command]
pub async fn mcp_system_prompt(state: tauri::State<'_, McpState>) -> Result<String, String> {
    let cfg = load_config();
    let enabled: Vec<_> = cfg.servers.into_iter().filter(|s| s.enabled).collect();
    if enabled.is_empty() {
        return Ok(String::new());
    }

    // 이미 실행 중인 서버의 툴 목록만 수집 (blocking tools/list는 prompt 빌드 시 피함)
    let mut lines = vec![
        "다음 도구들을 호출할 수 있습니다. 필요할 때만 사용하고, 아니면 일반 답변만 하세요."
            .to_string(),
        "호출 형식 (여러 번 사용 가능, 독립된 줄에):".to_string(),
        "<tool_use server=\"<서버명>\" name=\"<툴명>\" args='{\"json\":\"value\"}' />".to_string(),
        "".to_string(),
        "사용 가능한 도구:".to_string(),
    ];

    let servers = state
        .servers
        .lock()
        .map_err(|_| "servers lock 오류".to_string())?;

    let mut any_tool = false;
    for spec in &enabled {
        let Some(arc) = servers.get(&spec.name) else {
            continue; // 서버가 아직 시작 안 됨 — list_tools로 한 번 호출된 적 없음
        };
        let Ok(proc) = arc.lock() else { continue };
        if !proc.initialized {
            continue;
        }
        // 이미 initialized된 서버만 포함 (런타임에 수집된 툴 목록은 따로 저장 안 하므로
        // 여기선 서버 이름과 description만 노출. AI가 툴 이름 모르면 list_tools 한 번 UI에서 호출 필요)
        let desc = spec.description.as_deref().unwrap_or("");
        lines.push(format!("- 서버 `{}`: {}", spec.name, desc));
        any_tool = true;
    }

    if !any_tool {
        return Ok(String::new());
    }

    lines.push("".into());
    lines.push(
        "호출 예: <tool_use server=\"playwright\" name=\"screenshot\" args='{\"url\":\"http://localhost:3000\"}' />"
            .into(),
    );
    Ok(lines.join("\n"))
}

// ─── 테스트 ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_default_servers_empty() {
        let cfg = McpConfig::default();
        assert_eq!(cfg.servers.len(), 0);
    }

    #[test]
    fn server_spec_enabled_defaults_true() {
        let spec: McpServerSpec =
            serde_json::from_str(r#"{"name":"x","command":"y","args":[]}"#).unwrap();
        assert!(spec.enabled);
    }

    #[test]
    fn server_spec_name_required() {
        assert!(save_mcp_server(McpServerSpec::default()).is_err());
    }

    #[tokio::test]
    async fn command_exists_는_없는_명령을_false로_빠르게_판정한다() {
        assert!(!command_exists("lum-definitely-missing-command-xyz").await);
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        assert!(command_exists(shell).await);
    }

    #[test]
    fn read_line_capped_는_상한_내_줄을_읽고_초과를_거부한다() {
        let input: &[u8] = b"abc\ndef\n";
        let mut reader = BufReader::new(input);
        let mut line = String::new();
        assert_eq!(read_line_capped(&mut reader, &mut line, 4).unwrap(), 4);
        assert_eq!(line, "abc\n");
        assert_eq!(read_line_capped(&mut reader, &mut line, 4).unwrap(), 4);
        assert_eq!(line, "def\n");
        assert_eq!(read_line_capped(&mut reader, &mut line, 4).unwrap(), 0);

        let long: &[u8] = b"12345\n";
        let mut reader = BufReader::new(long);
        let err = read_line_capped(&mut reader, &mut line, 4).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn match_response_target_id_ok() {
        let line = r#"{"jsonrpc":"2.0","id":7,"result":{"x":1}}"#;
        let r = match_response(line, 7).unwrap().unwrap();
        assert_eq!(r["x"], 1);
    }

    #[test]
    fn match_response_wrong_id_returns_none() {
        let line = r#"{"jsonrpc":"2.0","id":99,"result":{}}"#;
        assert!(match_response(line, 7).is_none());
    }

    #[test]
    fn match_response_notification_returns_none() {
        // id 없는 notification
        let line = r#"{"jsonrpc":"2.0","method":"x/y","params":{}}"#;
        assert!(match_response(line, 7).is_none());
    }

    #[test]
    fn match_response_error_propagated() {
        let line =
            r#"{"jsonrpc":"2.0","id":7,"error":{"code":-32601,"message":"method not found"}}"#;
        assert!(match_response(line, 7).unwrap().is_err());
    }

    #[test]
    fn match_response_empty_line_returns_none() {
        assert!(match_response("", 7).is_none());
        assert!(match_response("not json", 7).is_none());
    }

    #[test]
    fn recommended_servers_7개_노출() {
        let list = mcp_recommended_servers();
        assert_eq!(list.len(), 7);
        assert!(list.iter().any(|s| s.name == "github"));
        assert!(list.iter().any(|s| s.name == "filesystem"));
        assert!(list.iter().any(|s| s.name == "git"));
        assert!(list.iter().any(|s| s.name == "context7"));
        assert!(list.iter().any(|s| s.name == "playwright"));
        assert!(list.iter().any(|s| s.name == "postgres"));
        assert!(list.iter().any(|s| s.name == "fetch"));
    }

    #[test]
    fn validate_required_env_필수키_누락이면_err() {
        let required = vec!["GITHUB_PERSONAL_ACCESS_TOKEN".to_string()];
        let env = HashMap::new();
        let err = validate_required_env(&required, &env).unwrap_err();
        assert!(err.contains("GITHUB_PERSONAL_ACCESS_TOKEN"));
    }
}
