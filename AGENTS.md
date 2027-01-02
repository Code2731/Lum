# AGENTS.md

This file provides guidance to Codex (Codex.ai/code) when working with code in this repository.

## Project Overview

LUM (Local Universal Machine) — Warp 스타일 블록 기반 AI 터미널 에뮬레이터.
- **UI Review**: [UI_REVIEW.md](./src/UI_REVIEW.md) 참조.
- **AI 백엔드**: mistralrs 0.8.1 (LUM 프로세스에 직접 임베딩, subprocess/HTTP 없음) + Gemini Cloud API 폴백
- **목표**: 비용 제로, 개인정보 보호. Ollama/TabbyAPI 불필요.
- **모델 저장**: `~/.lum_mistral_models/<safe_name>/` (GGUF 또는 BF16)

## Recent Phases (143–146)

> AGENTS.md 본문의 상세 설명은 Phase 120 기준입니다. 이후 변경은 아래 요약을 우선하세요.

- **Phase 143**: GPUI 워크스페이스 실험 확장 (experiments/gpui-workspace).
- **Phase 144 — 보안 경계·프라이버시·저장 무결성**:
  - `src-tauri/src/path_guard.rs` — 공용 경로 가드(cwd 경계, 금지 prefix, 민감 파일, HF 경로 탈출).
  - `src-tauri/src/fs_atomic.rs` — temp+fsync+rename 원자 쓰기(Unix 0600) → config/memory/history/lora/rag/session/workspace/scripts.
  - ReAct 읽기/`cwd`, MCP 서버, SSH 인자, `delete_model`, `edit_apply`, HF 다운로드 검증.
  - `cloud_consent` opt-in + Gemini 전송 전 시크릿 마스킹. XllmPanel 토글.
  - Tauri CSP(`csp`/`devCsp`), 데스크톱 커맨드 설정 연동.
  - **인앱 updater 제거**: 서명 키 없이 GitHub 릴리스 페이지 안내로 전환(`check_for_update`만 유지).
- **Phase 145 — SSRF·시크릿·MCP 권한·백업·스트림 취소**:
  - `validate_ai_base_url` — http/https만, 클라우드 메타데이터 주소 차단. xLLM/Ollama/skills URL 적용.
  - Healing dataset 저장/export/외부 분석 전 시크릿 마스킹.
  - MCP `mcp:server/tool` 화이트리스트, squad 브랜치 `--`/검증, LoRA YAML quoting, RAG 임베딩 8개 배치.
  - ReAct run별 백업 디렉터리 + 최근 5개 보관.
  - AI 스트림 취소를 요청별 플래그로 분리(`AiStreamCancel`).
  - recall 메모리 엔트리에 고유 ID 도입.
- **Phase 146 — Tauri 이벤트 공용 훅**:
  - `src/hooks/useTauriEvent.ts` — 늦은 listen resolve/언마운트/이벤트명 변경 시 리스너 누수 방지.
  - App/useLoraForge/usePrivacyLedger 마이그레이션, `aria-current` 접근성 수정.
- **Phase 147 — ReAct 이전 run 복원**:
  - run 디렉터리에 `manifest.json`을 남겨 새 run/앱 재시작 후에도 `react_agent_undo`가 가장 최근 run을 복원.
  - AGENTS.md를 Phase 146까지 현행화.
- **Phase 148 — SCIP 타임아웃·RAG 컨텍스트 가드**:
  - SCIP `precise_*`/`scip_status`를 `spawn_blocking` + 30초 타임아웃으로 실행 — 멈춘 서브프로세스가 UI/async 워커를 점유하지 않게.
  - `rag_context_for_file`: 민감 파일(.env/키) 제외 + 2MB 읽기 상한.
- **Phase 149 — clippy 경고 0건·CI 품질 게이트**:
  - `cargo clippy --no-default-features -- -D warnings` 통과(경고 46 → 0).
  - CI에서 clippy 경고를 에러로 승격.
- **Phase 150 — 의존성 감사**:
  - 코드에서 사용되지 않는 `ansi-to-react` 제거 — `linkify-it` 고위험(쿼드라틱 DoS) 전이 의존성 해소.
  - `npm audit --omit=dev --audit-level=high` 0 vulnerabilities.
- **Phase 151 — 워크스페이스 목록 가상화**:
  - `WarpListView` 블록 목록을 `react-virtuoso`로 전환(`customScrollParent`), 500줄 row JSX를 `renderBlockRow`로 추출.
  - `deltaOpenId` 스크롤을 `scrollToIndex`로 변경, 행 간격은 `mb-1.5`로 유지.
  - 테스트는 jsdom 한계로 `react-virtuoso`를 전체 렌더 목으로 대체.
- **Phase 152 — M24 후속 정리·dev 의존성 감사**:
  - 더 이상 읽지 않는 `blockRowRefs` 제거.
  - `react-virtuoso`를 Vite `vendor-virtuoso` 청크로 분리해 메인 번들 증가 완화.
  - `npm audit fix`로 dev 도구(vite/undici 등) 취약점 해소 — 전체 audit 0.
- **Phase 153 — M24 런타임 정합성**:
  - `WarpListView` 빈 상태 조기 return을 모든 훅 이후로 이동 — 빈→블록 전환 시 Rules of Hooks 위반(크래시) 수정.
  - `filtered` useMemo, Virtuoso `computeItemKey`, delta 포커스 복원 80ms.
  - Virtuoso `itemContent`를 stable ref로 고정해 부모 상태 변경 시 행 재렌더 최소화.
  - 회귀 가드: 빈 목록 → 블록 추가 전환 테스트.
- **Phase 154 — E2E 스모크 검증**:
  - Playwright Chromium 32/32 통과.
  - Vite 콜드 스타트 대응 테스트 타임아웃 60초.
  - 파일 탐색기 cd 테스트를 셸 안전 인용(플랫폼별) 검증으로 갱신.
- **Phase 155 — 번들 분리**:
  - `framer-motion`(125.76 kB) / `@xyflow/react`(176.47 kB)를 vendor 청크로 분리.
  - 메인 `index` 1,236 → 933 kB, gzip 368 → 268 kB.
- **Phase 156 — 아이콘 벤더 분리**:
  - `lucide-react`를 `vendor-icons`(26.64 kB)로 분리.
  - 메인 `index` 933 → 911 kB, gzip 268 → 260 kB.
- **Phase 157 — 번들 크기 회귀 가드**:
  - `npm run check:bundle` — 메인 `index-*.js` 1,000 kB 상한.
  - CI `npm run build` 직후 검사.
- **Phase 158 — React/Radix 벤더 분리**:
  - 함수형 `manualChunks`로 `vendor-react`(192.96 kB), `vendor-radix`(104.93 kB) 등 분리.
  - 메인 `index` 911 → 728 kB, gzip 260 → 202 kB.
- **Phase 159 — CI MVP readiness 게이트**:
  - `npm run mvp:readiness` (9/9 PASS)를 CI lint 직후 실행.
  - 핵심 PTY/AI/ReAct/Recall/Healing/LoRA/MCP/라우터/Code Intel surface 회귀 방지.
- **Phase 160 — all-targets clippy 게이트**:
  - 테스트 코드 60 warnings 정리(std Mutex across await → tokio Mutex, struct literal, map_or/vec/borrow).
  - CI clippy에 `--all-targets` 추가 — 테스트 코드까지 `-D warnings`.
- **Phase 161 — 보안 문서화**:
  - `SECURITY.md` — 위협 모델(LLM/저장소 출력 비신뢰), 경로 경계·클라우드 동의/마스킹·MCP 화이트리스트·SSRF·원자 저장·CSP·업데이터 불변식, 운영 가이드, 알려진 한계.
  - README 영/한 섹션에서 링크.
- **Phase 162 — 릴리스 준비 정합성**:
  - 루트 `LICENSE`(MIT) + `package.json` `license` 필드 추가 — README 배지와 실제 파일 일치.
  - `scripts/check-version.mjs` — `package.json`/`tauri.conf.json`/`Cargo.toml` 버전 3중 검사 + `--tag vX.Y.Z` 일치 검사. CI와 릴리스 워크플로에 연결.
  - 릴리스 워크플로: 기본 태그 v0.4.1 갱신, 제거된 인앱 업데이터 서명 환경변수 정리, 태그/버전 사전 검증.
  - 릴리스 후 `SHA256SUMS.txt` 자동 생성·업로드 잡 추가. 설치 파일 무결성 검증 가능.
  - CI: `npm ci` 고정 설치 + 프로덕션 의존성 `npm audit --audit-level=high` 게이트.
- **Phase 163 — 동적 UI 데드코드 제거·CSP 강화**:
  - 어디에서도 import되지 않고 `react@19/umd` 404로 동작하지 않던 `DynamicUIRenderer`(+테스트) 제거.
  - 미사용 `@babel/standalone` 의존 제거(lockfile 포함).
  - `tauri.conf.json` CSP에서 `unpkg.com`/`cdn.tailwindcss.com` 제거 — 프로덕션 script/style을 `'self'`로 제한.
  - `securityConfig.test.ts`에 외부 script/style origin 금지 회귀 가드 2건 추가.
- **Phase 164 — 음성 입력 상태 정합성·테스트 안정화**:
  - `useVoiceInput`: `isRecordingRef`와 state를 `updateRecordingState`로 함께 갱신 — effect flush 전 `isRecordingRef`가 낡아 이전 세션 이벤트가 통과하던 창 제거.
  - 새 세션 `start_voice_recording` IPC 진행 중(`voiceBusyRef`) 도착한 이전 세션 transcript도 차단.
  - WarpInputBar 음성 테스트의 고정 30/40ms sleep을 `waitFor` 기반으로 교체하고, start 대기 중 stale 이벤트 무시 회귀 가드 1건 추가.
- **Phase 165 — Rust 의존성 보안 감사·호환 업데이트**:
  - `Cargo.lock` 호환 업데이트: serde_json 1.0.157, url 2.5.9, crossbeam-epoch 0.9.21, cookie 0.18.4, h2 0.4.21, rustls 0.23.49, rustls-webpki 0.103.17, snow 0.9.7.
  - `cargo-audit` 기준: 전체 lockfile advisory 90 → 74, 기본 빌드 그래프 35 → 19 (남은 19건은 libp2p 0.53 전이 의존성).
  - `scripts/check-rust-audit.mjs` + `src-tauri/audit-baseline.json` 추가 — 기본 빌드 그래프만 검사해 신규 advisory만 CI 차단, 기존 19건은 사유와 함께 기준선 허용.
  - CI에 `cargo-audit` 설치(`taiki-e/install-action`) + `npm run audit:rust` 단계 추가.
  - libp2p 0.57 업그레이드는 `mistralrs-core`(`serde-saphyr`)의 `regex <1.13` 제약과 충돌해 보류.
- **Phase 166 — ReAct 셸 명령 안전 게이트 강화**:
  - `sandbox.rs`: 소문자/공백 정규화 + 셸 세그먼트 분해(`;`, `&&`, `||`, `|`) 후 구조적 검사 추가.
  - 차단: `rm` 플래그 재배열/치명적 대상(`/`, `~`, `$HOME`, 시스템 디렉터리, `--no-preserve-root`), fork bomb, 블록 디바이스 직접 쓰기, PowerShell 루트 재귀 삭제.
  - 위험: 재귀 `rm`, 원격 스크립트 파이프→셸(`curl | sudo bash`, `bash <(curl ...)`), PowerShell `-enc`, 시스템 전원 제어.
  - `sandbox::tests` 12건 추가(기존 분류 유지 + 우회/오탐 가드). ReAct는 `Blocked`/`Dangerous`를 자동 거부한다.
- **Phase 167 — Markdown 링크 스킴 검증**:
  - `src/utils/markdownLinks.ts` — `http(s)`/`mailto`만 허용, `javascript:`/`data:`/`file:`/상대경로/제어문자 포함 href는 unsafe.
  - `AIChatPanel`(AI 응답)과 `MarkdownViewerPanel`(문서 뷰어)에 공용 분류기 적용 — unsafe 링크는 클릭 불가 텍스트, 외부 링크는 `noopener noreferrer`.
  - 원시 HTML은 `react-markdown` 기본 동작대로 실행되지 않음을 컴포넌트 테스트로 고정.
  - `markdownLinks` 단위 3건 + 컴포넌트 2건 추가.
- **Phase 168 — libp2p 0.57 전환·Rust advisory 0**:
  - `libp2p` 0.53 → 0.57.1 (`json`, `macros` feature 추가), 미사용 direct `libp2p-request-response` 제거. `swarm.rs` 코드 변경 없이 컴파일.
  - `vendor/serde-saphyr` 0.0.16 원본 소스 vendoring + `[patch.crates-io]`: `mistralrs-core`가 고정한 `regex <1.13`과 gossipsub 0.50의 `regex ^1.13` 충돌을 regex 상한 제거로 해소.
  - `webpki-roots@1.0.7` → `1.0.10` 갱신.
  - `cargo-audit`: 전체 lockfile advisory 90 → 47(optional 기능 전용 의존성), 기본 빌드 그래프 35 → **0**. `audit-baseline.json` 허용 목록 비움.
- **Phase 169 — Tauri opener 권한 최소화**:
  - `capabilities/default.json`: `opener:default` 제거 → `opener:allow-open-url`을 `http://*`/`https://*`로 명시 스코프 + `opener:allow-reveal-item-in-dir`만 허용. `open-path`/`mailto:`/`tel:` 권한 없음.
  - 프론트의 모든 `openPath` 호출을 `revealItemInDir`로 전환(작업 공간 파일, 음성 훅/transcript, LoRA 결과 폴더). TerminalPane 로컬 경로의 `file://` openUrl 제거 → http(s)는 `openUrl`, 로컬 경로는 탐색기 표시.
  - XllmPanel/FileExplorerPanel 버튼·툴팁·메시지를 "탐색기에서 보기" 의미로 정리, 테스트 opener mock 갱신.
  - `securityConfig.test.ts`에 capability 회귀 가드 추가(`opener:default`/`open-path`/`shell:`/`fs:` 부재 + URL 스코프).
- **Phase 170 — 릴리스 파이프라인 품질 게이트**:
  - `release.yml`에 `quality` 잡 추가 — `npm ci`, npm audit, 태그/버전 검사, lint, MVP readiness, Vitest, build/check:bundle, fmt, `cargo check`/clippy, `cargo test --no-default-features`, `cargo-audit`, Playwright E2E를 모두 통과해야 `build`(플랫폼 매트릭스) 시작.
  - `RELEASE_TAG`를 워크플로 전역 `env`로 승격하고 `checksums`는 `build` 완료 후 그대로 실행.
- **Phase 171 — Voice hook 보안 강화**:
  - `LUM_VOICE_START_CMD`/`LUM_VOICE_STOP_CMD`(env 훅) 실행 전 `sandbox::verify_command_safety` 적용 — `Blocked`/`Dangerous`는 `LUM_VOICE_ERROR::HOOK_COMMAND_BLOCKED::`로 거부.
  - 스크립트 훅은 `~/.lum_whisper` 바로 아래 실제 파일만 허용(`validate_voice_hook_script_path_within`), 심볼릭 링크 탈출·하위 디렉터리·디렉터리 실행 거부. `resolve_voice_hook`과 `run_script_capture` 양쪽에서 검증.
  - `audio::tests` 3건 추가(env 차단 + 상태 롤백, stop env 차단, 스크립트 경로 경계/심볼릭 링크).
- **Phase 172 — LAN LLM 검색 보안 강화**:
  - `is_private_lan_ipv4`: RFC1918(`10/8`, `172.16/12`, `192.168/16`)만 스캔 허용 — 공인 IP/Loopback/Link-local/CGNAT 대역은 거부하고 감지 실패 시 명시적 오류.
  - probe 클라이언트에 리다이렉트 금지(`Policy::none()`), `no_proxy()` 적용, 응답 본문 1MB 상한(`read_limited_body`).
  - `lan_discovery` 단위 테스트 1건 추가(사설/비사설 경계).
- **Phase 173 — Tauri 미사용 플러그인 권한 제거·Markdown 외부 링크 라우팅**:
  - `capabilities/default.json`에서 프론트가 사용하지 않는 `dialog:allow-open`, `global-shortcut:default` 제거(파일 선택/전역 단축키는 Rust 백엔드 직접 호출).
  - `AIChatPanel`/`MarkdownViewerPanel` 외부 http(s) 링크 클릭 시 `preventDefault` 후 `openUrl`로 시스템 브라우저에 위임 — Tauri 웹뷰 내 이동 차단.
  - `securityConfig.test.ts` capability 가드 확장 + 링크 클릭 테스트에 `openUrl` 호출 검증 추가.
- **Phase 174 — optional 의존성 advisory 호환 업데이트**:
  - `Cargo.lock` 호환 갱신: `openssl` 0.10.82(`openssl-sys` 0.9.118), `quinn-proto` 0.11.19, `quinn-udp` 0.5.16, `webpki-root-certs` 1.0.12, `fastbloom` 0.17.0.
  - `cargo-audit` 전체 lockfile advisory 47 → 30 (모두 `embedded-ai`/`local-ai` optional 전용). 기본 빌드 그래프 0건 유지, `audit:rust` 통과.
  - 잔존 30건은 `quick-xml`/`zip`/`libsqlite3-sys`/`gix-features`/`zstd-safe`/`zstd-sys` — `mistralrs` 고정 rev·상위 major 제약으로 후속 처리.
- **Phase 175 — Tauri core capability 최소화·리사이즈 권한 복구**:
  - `capabilities/default.json`: `core:default` 제거 → `core:event:default` + 실제 사용하는 window 명령 6개만 허용.
  - 누락됐던 `core:window:allow-start-resize-dragging` 추가(창 가장자리 리사이즈), 미사용 `allow-set-focus` 제거.
  - `securityConfig.test.ts`에 core 권한 정확 목록 회귀 가드 추가.
- **Phase 176 — Tauri 웹뷰 내비게이션 가드**:
  - `src-tauri/src/navigation_guard.rs` + `lib.rs` `.plugin(navigation_guard::init())` — `on_navigation`으로 앱 origin(`tauri://localhost`, `http(s)://tauri.localhost`) 외 웹뷰 이동 차단.
  - 디버그 빌드에서만 Vite dev 서버(`http://127.0.0.1:1420`, `http://localhost:1420`) 허용(`cfg!(debug_assertions)`), `file:`/`javascript:`/`data:`/위장 호스트 거부.
  - `navigation_guard::tests` 4건 추가(허용 origin, dev/prod 구분, 외부/위장 호스트, 위험 스킴).
- **Phase 177 — ReAct 민감 파일 쓰기/삭제 차단**:
  - `validate_safe_path`에 `path_guard::is_sensitive_file` 검사 추가 — `.env*`(템플릿 제외), 키·인증서(`.pem`/`.key`/`.p12`/`.pfx`), `id_rsa`, `credentials*`, `.npmrc` 등은 `write_file`/`apply_patch`/`delete_file` 모두 거부.
  - `react_agent::tests` 3건 추가(경로 게이트 민감 파일/템플릿 허용, write 미생성, patch/delete 미변경).
- **Phase 178 — AI HTTP 클라이언트 리다이렉트 차단(SSRF 우회 방지)**:
  - `src-tauri/src/http_client.rs` — `ai_client_builder(timeout)`가 `redirect(Policy::none())`을 강제.
  - AI 백엔드/임베딩 호출 클라이언트 26곳을 공용 빌더로 전환(`ai`, `ollama`, `xllm`, `rag`, `recall`, `history`, `skills`, `healing_dataset`, `agent`, `react_agent`, `git`)하고 `unload_xllm_model`에는 30초 타임아웃 추가.
  - `http_client::tests` 1건 — 로컬 302 서버로 리다이렉트 미추적 검증.
- **Phase 179 — 테스트 명령 안전 게이트**:
  - `commands/test_runner.rs`: `validate_test_command` 추가 — `sandbox::verify_command_safety`의 `Blocked`/`Dangerous`는 `LumError::Security`로 거부.
  - `package.json`의 `scripts.test`가 위험 명령이면 `detect_test_command`가 `None` 반환(에이전트 자동 테스트 실행 차단), 사용자 지정 `run_tests` 명령도 실행 전 검증.
  - `test_runner::tests` 3건 추가(악성 test 스크립트 2종, 허용/차단 헬퍼, 위험 커스텀 명령 거부).
- **Phase 180 — Markdown mailto 링크 라우팅 정합성**:
  - `capabilities/default.json` open-url 스코프에 `mailto:*` 명시 허용(`tel:`/`open-path`는 계속 불허).
  - `AIChatPanel`/`MarkdownViewerPanel`에서 `mailto:` 링크도 `preventDefault` 후 `openUrl`로 라우팅 — navigation guard와 충돌하지 않도록 정리.
  - 링크 테스트에 `mailto:` 클릭 `openUrl` 호출 검증 추가.
- **Phase 181 — 로컬 데이터 파일 권한 강화**:
  - `fs_atomic::ensure_private_dir`(Unix 0700) / `restrict_file_permissions`(Unix 0600) 추가.
  - `healing_dataset`: append 파일을 생성 시 0600으로 열고 기존 파일 권한 보정, export를 `atomic_write_str`로 전환.
  - ReAct 백업 루트·run 디렉터리 0700, 백업 사본 파일 0600 적용.
  - `fs_atomic::tests` 1건 추가(크로스 플랫폼 생성 + Unix 권한 검증).
- **Phase 182 — 음성 녹음 파일 권한 강화**:
  - `~/.lum_whisper`·`recordings`를 `ensure_private_dir`(Unix 0700)로 생성.
  - 녹음 WAV를 `OpenOptionsExt::mode(0o600)`로 생성 시점부터 0600, 기본 훅 템플릿은 `atomic_write_str`로 생성.
  - 기존 WAV 테스트에 Unix 0600/0700 권한 검증 추가.
- **Phase 183 — 누락 저장소 원자 쓰기·비공개 권한**:
  - `mcp.rs`(`~/.lum_mcp.json`, MCP 환경 토큰 포함), `skills.rs`(`~/.lum_skills.json`), `ssh_profiles.rs`(`~/.lum_ssh_profiles.json`)의 `std::fs::write`를 `fs_atomic::atomic_write_str`로 전환.
  - `lora_forge` 실행 디렉터리(`~/.lum_lora_runs`, `<id>/`) 0700 및 `config.yaml` 원자 0600 쓰기.
- **Phase 184 — 워크스페이스 편집 원자 쓰기**:
  - `fs_atomic::atomic_write_preserve_permissions` 추가 — 기존 파일 권한 보존(신규 파일 Unix 0600), temp+fsync+rename.
  - `edit_apply::apply_edit_block`과 ReAct `write_file`/`apply_patch`의 `std::fs::write`를 해당 헬퍼로 전환.
  - `fs_atomic::tests` 1건 추가(기존 0640 권한 보존·신규 0600 검증).
- **Phase 185 — 최종 릴리스 검증·npm 취약점 수정**:
  - `npm audit fix`로 high 2건 해소: `es-toolkit` 1.45.1→1.54.0, `parse5` 8.0.0→8.1.1, `entities` 6.0.1→9.0.0 (`package-lock.json`). `npm audit` 0.
  - 전체 검증: `cargo test` 497+18, clippy 0, fmt, Vitest 2,190, build/check:bundle 728.5 kB, mvp:readiness 9/9, check:version, `audit:rust` 신규 0(lockfile 30건은 optional 전용), Playwright E2E 32/32.
  - 참고: E2E를 빌드·Vitest와 동시에 병렬 실행한 경우 1건 60초 타임아웃이 발생했으나, 단독 실행 시 32/32 통과(CI는 순차 실행).
- **Phase 186 — AI base URL 메타데이터 우회 차단 강화**:
  - `validate_ai_base_url`을 문자열 exact-match에서 IP 정규화 검사로 교체 — IPv4 link-local/unspecified·Alibaba 메타데이터, IPv6 link-local/unspecified/AWS 메타데이터, IPv4-mapped/compatible IPv6, 후행 점, 10진/16진 IPv4 표기, 메타데이터 도메인 차단.
  - `validate_ai_base_url_메타데이터_우회_변형_차단` 테스트 추가(차단 10종·허용 5종).
- **Phase 187 — Tauri 이벤트 권한 최소화**:
  - `capabilities/default.json`: `core:event:default`(emit/emit-to 포함) → `core:event:allow-listen`, `core:event:allow-unlisten`만 허용.
  - `securityConfig.test.ts` core 권한 정확 목록 갱신.
- **Phase 188 — 스트리밍 응답 크기 상한 공용화**:
  - `http_client::read_limited_bytes` 추가 — `Content-Length` 누락/거짓에도 스트림 상한(1MB) 강제.
  - `skill_import_url`의 `response.text()` 무제한 읽기를 상한 읽기 + UTF-8 검증으로 교체, `lan_discovery`도 공용 헬퍼 사용.
  - `http_client::tests` 1건 추가 — Content-Length 없는 64B 청크 응답을 상한 16B에서 거부, 128B에서 허용.
- **Phase 189 — 모델 다운로드 무결성 강화**:
  - `mistral_setup::hf_download_file`: `.lum-part-<pid>` 임시 파일에 스트리밍, Content-Length와 실제 바이트 수 비교, `fsync` 후 `rename`으로 교체.
  - 실패·취소 시 임시 파일 삭제 — 부분 파일이 캐시 모델로 오인되어 로드되는 문제 방지. `Content-Length: 0` 진행률 계산 0-division 방지.
- **Phase 190 — 모델 관리 다운로드 무결성 확장**:
  - `http_client::verify_download_complete` 공용 헬퍼 + 테스트 추가(일치/헤더 없음/0/불일치).
  - `models.rs` HF 다운로드도 `.lum-part-<pid>` 임시 파일 → 길이 검증 → `fsync` → `rename`으로 전환하고, 실패·취소 시 미완성 `out_dir`과 취소 맵 정리.
  - `mistral_setup`도 공용 길이 검증 헬퍼 사용.
- **Phase 191 — 셸 init 파일 안전한 경로·권한**:
  - `terminal.rs`의 zsh `ZDOTDIR`·bash `--init-file`을 공용 임시 디렉터리 고정 경로에서 `~/.lum_shell_init/`(ensure_private_dir 0700) 하위로 이동.
  - init 파일을 `atomic_write_str`(0600)로 생성, 실제 `.zshenv`/`.zprofile`이 없으면 이전 포워딩 파일 삭제.
  - 테스트 가능한 `write_bash_init_file`/`write_zsh_zdotdir_files` 분리 + 회귀 테스트 1건(경로·내용·Unix 권한 검증).
- **Phase 192 — Healing dataset rewrite 원자 쓰기**:
  - `healing_dataset::rewrite_records`(망각 처리)의 `File::create` 직접 쓰기를 `atomic_write_str`로 전환 — 원자 교체 + Unix 0600.
- **Phase 193 — 테스트 실행 출력 상한 버퍼링**:
  - `test_runner::run_tests`의 `wait_with_output()`(무제한 버퍼)을 stdout/stderr 각 1MB `read_capped` 스트리밍 읽기 + `child.wait()` 타임아웃 감시로 교체.
  - 타임아웃 시 `start_kill()` 명시, 최종 반환은 기존처럼 tail 8KB.
  - `test_runner::tests` 1건 추가(`read_capped` 상한 검증).
- **Phase 194 — Whisper 전사 명령 안전 게이트**:
  - `audio::run_shell_capture`에 `sandbox::verify_command_safety` 적용 — `LUM_WHISPER_CPP_CMD` 포함 모든 셸 캡처 명령의 `Blocked`/`Dangerous` 실행 차단(`COMMAND_BLOCKED`).
  - `audio::tests` 1건 추가(차단 명령 거부 + 안전한 `echo` 실행).
- **Phase 195 — 정기 보안 감사 워크플로**:
  - `.github/workflows/security-audit.yml` 추가 — 매주 월요일 03:00 UTC + 수동 실행으로 `npm audit --omit=dev --audit-level=high`와 `npm run audit:rust` 실행.
- **Phase 196 — GitHub Actions SHA 고정**:
  - `ci.yml`, `release.yml`, `security-audit.yml`의 모든 `uses:`를 커밋 SHA로 고정(버전 주석 유지) — 태그 이동/탈취 공급망 공격 방지.
  - YAML 파싱 검증 완료. `dtolnay/rust-toolchain@stable`도 현재 stable SHA로 고정되어 Rust 업데이트 시 수동 SHA 갱신 필요.
- **Phase 197 — 워크플로 공급망 회귀 가드**:
  - `scripts/check-workflows.mjs` (`npm run check:workflows`) — 모든 워크플로 `uses:`가 40자 커밋 SHA인지 검사(로컬 `./` 액션 및 `@sha256` docker 다이제스트 허용). `dtolnay/rust-toolchain`은 `with: toolchain:` 명시도 필수.
  - CI·릴리스 `quality` 잡에 `check:workflows` 연결, 4개 `rust-toolchain` 스텝에 `toolchain: stable` 명시.
  - `scripts/check-workflows.test.mjs` 6건 추가.
- **Phase 198 — Whisper 모델 다운로드 방어 강화**:
  - `audio::ensure_native_whisper_model` — 리다이렉트는 HTTPS + 비메타데이터 호스트 최대 5회만 추적, 연결 15초/읽기 30초 타임아웃, Content-Length·스트림 누적 4GiB 상한.
  - `~/.lum_whisper`·`models` Unix 0700, 임시 `.part-*` 파일 생성 시점 `0600`, `flush`→`fsync`→rename, 실패·rename 실패 시 임시 파일 삭제.
  - `audio::tests` 3건 추가(리다이렉트 정책/HTTP 리다이렉트 미추적/크기 상한 경계).
- **Phase 199 — 공용 HTTPS 리다이렉트 정책·HF 다운로드 강화**:
  - `http_client::https_redirect_policy`/`is_allowed_https_redirect_url`/`read_json_limited` 공용화 — HTTPS + 비메타데이터 호스트, 최대 5회 리다이렉트, 응답 상한 JSON 파싱. Whisper 다운로드도 공용 정책으로 전환.
  - `models.rs` — 상태 확인/API/다운로드 클라이언트에 안전 리다이렉트·타임아웃(30초/60초 읽기) 적용, HF API JSON 8MB 상한, 다운로드 전 `path_guard::safe_relative_join`으로 모든 HF 파일 경로 검증(경로 traversal 차단).
  - `mistral_setup.rs` — HF 다운로드/파일 목록 클라이언트에 안전 리다이렉트·타임아웃·8MB JSON 상한 적용.
  - `updater.rs` — GitHub Releases API에 안전 리다이렉트·HTTP 상태 확인·512KB JSON 상한 적용.
  - 회귀 가드 2건 추가(`http_client` 정책 2건, `models` 경로 검증 1건, `audio` 중복 테스트 정리).
- **Phase 200 — 상한 텍스트 읽기 공용화**:
  - `fs_atomic::read_text_limited(path, max_bytes)` — 상한+1바이트만 읽어 크기/UTF-8 검증(TOCTOU·OOM 방지).
  - 적용: `rag.rs` 인덱싱·`rag_context_for_file`(2MB), `call_graph.rs`/`repo_map.rs`(500KB), `context.rs`(2MB/1.2MB, package.json/Cargo.toml 1MB), ReAct `read_file`(8MB)과 모듈 import 파서(240KB), `mcp_server.rs` `read_file`/`read_file_lines`(8MB), 음성 전사/Whisper 출력 파일(1MB).
  - `squad.rs` `~/.lum_squads.json` 저장을 `atomic_write_str`로 전환.
  - 회귀 가드 2건 추가(`fs_atomic` 상한 읽기, `audio` 전사 상한).
- **Phase 201 — AI 백엔드 HTTP 응답·스트림 상한**:
  - `http_client`: `AI_JSON_RESPONSE_LIMIT_BYTES`(8MB), `AI_ERROR_BODY_LIMIT_BYTES`(64KB), `AI_STREAM_MAX_BYTES`(16MB), `AI_STREAM_MAX_LINE_BYTES`(64KB), `account_stream_bytes`, `read_error_body_limited` 추가.
  - Ollama/xLLM/Gemini/임베딩/모델 목록의 `.json()`을 `read_json_limited`로 전환, 오류 응답 `.text()`를 `read_error_body_limited`로 전환.
  - SSE 스트리밍(xLLM chat/model load, Ollama chat)에 누적 바이트·줄 버퍼 상한 적용.
  - `http_client::tests` 1건 추가(스트림 예산/오버플로).
- **Phase 202 — 로컬 명령 출력·MCP stderr·편집 읽기 상한**:
  - `process_io::output_capped` 신규 — stdout/stderr를 별도 스레드로 동시에 drain하며 각각 상한까지 보관, 초과분 폐기(파이프 교착 방지).
  - 적용: `git.rs`(4MB), `context.rs`/`squad.rs`(1MB), `mcp_server.rs` `tool_git_diff`(4MB, 절단 표시), stderr 64KB.
  - `mcp.rs` — stderr 리더를 `read_line_capped`(16KB)로 전환, `~/.lum_mcp.json` 로드 4MB 상한.
  - `edit_apply.rs`/ReAct `apply_patch` 대상 파일 읽기 8MB 상한.
  - 회귀 가드 3건 추가(`process_io` 2건, `mcp` `read_line_capped` 1건).
- **Phase 203 — 음성 서브프로세스 출력 상한·타임아웃 정리**:
  - `process_io::output_capped_tokio` 신규 — 비동기 자식 프로세스 stdout/stderr 각 상한 수집, 양쪽 파이프 동시 drain, 타임아웃 시 `start_kill` + `kill_on_drop`.
  - `audio.rs` — 보이스 훅 셸(`run_shell_capture`)·스크립트(`run_script_capture`)·`whisper-cli` 실행을 `.output()`에서 공용 상한 캡처(각 1MB)로 전환.
  - 회귀 가드 2건 추가(`process_io` 비동기 상한/타임아웃 kill).
- **Phase 204 — SCIP·LoRA Forge·하드웨어 프로세스 상한**:
  - `scip.rs` — `print` 출력 8MB 상한(초과/절단 시 후보 건너뜀), 인덱스 빌드 1MB 버퍼 + 120초 타임아웃(kill)으로 `wait_with_output` 대체.
  - `lora_forge.rs` — 학습 로그를 4KB/줄 상한(`next_line_bounded`, 절단 표시)으로 스트리밍, Python 런타임 감지 15초 타임아웃, `~/.lum_lora_runs.json` 로드 8MB 상한.
  - `hardware.rs` — nvidia-smi/wmic/powershell 감지 명령 256KB 상한, `xllm.rs` `ps` 출력 1MB 상한.
  - 회귀 가드 1건 추가(`lora_forge` 긴 줄 절단).
- **Phase 205 — lum-mcp-server 입력 줄·디렉토리 목록 상한**:
  - `mcp::read_line_capped` 공개화, `lum-mcp-server` stdin 요청 한 줄 16MB 상한(초과 시 JSON-RPC 파싱 오류 후 종료).
  - `list_directory` 응답을 최대 2000개 항목·512KB로 제한(`format_directory_entries`, 초과 시 생략 표시).
  - 회귀 가드 1건 추가(항목 수/바이트 상한).
- **Phase 206 — 로컬 JSON 저장소 로드 상한**:
  - `read_text_limited` 적용: config/MCP/SSH/scripts 4MB, session/workspace/skills/LoRA runs 8MB, history 32MB, memory/healing dataset 64MB, squad/ReAct manifest/`package.json` 1MB.
  - 회귀 가드 1건 추가(`load_config` 상한 초과 파일 기본값 폴백).
- **Phase 207 — ReAct list_dir 관찰 상한**:
  - `list_dir_tool`을 `format_dir_entries`로 분리 — 최대 2000개 항목·256KB 수집 후 정렬, 초과 시 생략 표시, 최종 결과 `truncate`(4000자).
  - 회귀 가드 1건 추가(항목 수/바이트 상한).
- **Phase 208 — 컨텍스트 민감 파일 제외·디렉토리 스캔 상한**:
  - `context.rs` `append_file`이 `path_guard::is_sensitive_file`로 `.env`/`credentials*`/키 파일을 AI 컨텍스트에서 제외.
  - `append_dir` 스캔을 최대 5000개 항목·깊이 32로 제한, 초과 시 생략 표시.
  - 회귀 가드 1건 추가(민감 파일 제외 — 디렉토리/직접 파일 경로).
- **Phase 209 — sandbox 권한·디스크 유틸리티 분류 보강**:
  - `chmod` 구조적 분석: 재귀 `chmod` 치명적 대상은 Blocked, `0777`/`666`/`a+rwx`/`o+w` 등 월드 쓰기 권한은 Dangerous.
  - 디스크 파괴 도구(`wipefs`/`blkdiscard`/`sgdisk`/`sfdisk`/`parted`/`fdisk`/`mkswap`/`shred`) 블록 디바이스 대상은 Blocked, 일반 파괴 사용은 Dangerous(`fdisk -l`/`parted --list`는 Safe).
  - 회귀 가드 2건 추가.
- **Phase 210 — 모델 다운로드 디렉토리 symlink 경계**:
  - `path_guard::prepare_child_dir` — 모델 루트 생성/canonicalize, 자식 폴더 symlink·비디렉터리 거부, 루트 하위 재확인.
  - `path_guard::safe_relative_target_within` — HF 파일 경로의 기존 구성요소에 symlink가 있으면 거부.
  - `models.rs`/`mistral_setup.rs` 다운로드 경로에 적용(다운로드 전 폴더 symlink 탈출 차단).
  - 회귀 가드 2건 추가(자식 디렉터리 생성/파일 거부, Unix symlink 탈출 거부).
- **Phase 211 — 모델 다운로드 임시 파일 생성 경계**:
  - `fs_atomic::temp_sibling_path`(고유 숨김 임시 경로) + `create_private_new_file`(`create_new`, Unix 0600) 추가.
  - `models.rs`/`mistral_setup.rs` HF 다운로드 임시 파일을 `File::create`에서 교체 — 기존 파일/심볼릭 링크 덮어쓰기 방지.
  - 회귀 가드 1건 추가(고유 경로/이미 존재 시 실패/Unix 권한).
- **Phase 212 — 로컬 삭제 명령 경로 경계 강화**:
  - `path_guard::resolve_existing_dir_under`/`resolve_existing_child_dir` — 루트 하위 일반 디렉터리 canonical 경로만 반환(None 허용, symlink/밖/루트 자신 거부).
  - `squad_remove`·`lora_forge_remove`·`delete_mistral_model`이 검증된 디렉터리만 `remove_dir_all`, squad 브랜치 삭제는 브랜치명 검증 후 실행.
  - 회귀 가드 1건 추가(안전 디렉터리만 반환/탈출·파일·루트 거부).
- **Phase 213 — ReAct manifest 복원 경로 검증 순서 보강**:
  - `restore_from_manifest`가 `create_dir_all` 전에 `safe_relative_target_within`으로 entry를 검증하고 `cwd`를 canonicalize.
  - 백업 원본(`run_dir.join(rel)`)에도 같은 상대 경로/symlink 검증 적용.
  - 회귀 가드 1건 추가(manifest traversal entry가 외부 디렉터리를 만들지 않음).
- **Phase 214 — edit_apply 민감 파일/symlink 가드·새 파일 원자 생성**:
  - `edit_apply::safe_path`가 최종 대상 symlink와 민감 파일을 거부(ReAct/컨텍스트와 동일 정책).
  - 새 파일 생성을 `create_private_new_file`(create_new + Unix 0600) + `sync_all`로 전환.
  - 회귀 가드 1건 추가(민감 파일·Unix symlink 거부, 일반 편집 정상).
- **Phase 215 — 프로덕션 CSP 최소화**:
  - 프로덕션 `script-src`에서 `'wasm-unsafe-eval'` 제거(`'self'`만 허용), `frame-src`를 `'none'`으로 전면 차단.
  - `securityConfig.test.ts` 회귀 가드 2건 추가, Vitest 2,198건·lint·build·bundle 통과.
- **Phase 216 — 클라우드 전송 시크릿 마스킹 패턴 확장**:
  - `redact_secrets`: `github_pat_`/`glpat-`/`npm_`/`pypi-`/Stripe `sk_live_`·`sk_test_`·`rk_live_`·`rk_test_`/DigitalOcean/`xoxe-` 접두사, JWT(`eyJ...`), `Basic <base64>` 마스킹 추가.
  - "basic authentication" 같은 일반 문장 오탐 방지 가드 포함.
  - 회귀 가드 1건 추가.
- **Phase 217 — ReAct write_file 신규 파일 create_new·fsync 정리**:
  - `fs_atomic::create_private_new_file_sync` 추가(`create_new` + Unix 0600).
  - `write_file`(`overwrite=false`)는 `create_new` 생성 후 `write_all`→`sync_all`, 성공 후 `record_created_file`로 `Created` 백업 기록(실패 시 생성 파일 삭제).
  - `overwrite=true`는 기존 백업→원자 교체 경로 유지.
- **Phase 218 — MCP 설치 명령 확인 타임아웃·출력 상한**:
  - `mcp::command_exists`를 동기 `.status()`에서 `output_capped_tokio`(5초 타임아웃, 64KB 상한)로 전환.
  - 회귀 가드 1건 추가(없는 명령 false / 셸 명령 true).
- **Phase 219 — 릴리스 품질 게이트 재검증**:
  - `cargo fmt --check`, `cargo clippy --no-default-features --all-targets -- -D warnings`, `cargo test --no-default-features` 529 + 19, Vitest 2,198, Playwright 32/32, `npm run lint`, `npm run build`, `npm run check:bundle` 728.5 kB, `npm run check:version` 0.4.1, `npm run check:workflows` 3개/19개, `npm run mvp:readiness` 9/9, `npm audit --omit=dev --audit-level=high` 0 vulnerabilities 통과.
  - 로컬 `cargo-audit` 바이너리 미설치로 `audit:rust`는 이번 로컬 재실행에서 제외(의존성 변경 없음, CI·주간 감사 워크플로가 수행).
- **Phase 220 — Markdown 미리보기 경계·저장소 정합성**:
  - `context::read_text_file`이 민감 파일(`.env.md` 등)과 symlink를 거부.
  - `healing_dataset` append에 `sync_all` 추가.
  - `squad` 저장소 뮤텍스 직렬화 + `~/.lum_squads` `ensure_private_dir`(Unix 0700).
  - 회귀 가드 1건 추가(민감 md/symlink 거부, 일반 md 미리보기).
- **Phase 221 — LoRA run 출력 디렉터리 경계 검증**:
  - `resolve_run_output_dir` — `run.id` 단일 컴포넌트 검증 + `<runs_root>/<run.id>`와 `output_dir` canonical 일치 확인.
  - `lora_forge_can_load`·자동 hot-swap에서 경계 밖/다른 run 디렉터리는 거부/skip.
  - 회귀 가드 1건 추가(정상/루트 밖/다른 run/traversal id).
- **Phase 222 — Rust 의존성 감사 재실행**:
  - `cargo-audit` 0.23.0 설치 후 `npm run audit:rust`: 기본 빌드 그래프 448개 패키지 검사, 새 advisory 0건.
  - 전체 lockfile advisory 34건은 모두 optional 기능 전용(기본 그래프 밖) 확인; `SECURITY.md` 기준일·내역 갱신.
- **Phase 223 — SCIP 인덱스 경로 symlink 경계**:
  - `build_scip_backend_status`가 `<workspace>/.lum_scip`을 `prepare_child_dir`로만 준비하고 안전하지 않으면 `index_exists=false`(symlink 추적 안 함).
  - `scip_rebuild_index`가 `.lum_scip/<language>` canonical 경로를 강제해 외부 SCIP 바이너리에 symlink 탈출 경로를 전달하지 않음.
  - 회귀 가드 2건 추가(`.lum_scip` 파일 차단, Unix symlink 탈출 차단).
- **Phase 224 — SCIP 바이너리 감지 타임아웃**:
  - `process_io::status_with_timeout` 추가(동기 프로세스 polling + 타임아웃 kill).
  - `scip::has_binary`가 `--help`를 5초 타임아웃으로 확인해 멈춘 `scip-*`가 `scip_status` UI를 무한 대기시키지 않게 함.
  - 회귀 가드 1건 추가(빠른 명령 통과/느린 명령 TimedOut).
- **Phase 225 — 외부 프로세스 kill_on_drop 보강**:
  - ReAct `run_command_with_cancel`와 LoRA `build_command`에 `kill_on_drop(true)` 추가.
- **Phase 226 — AI URL IPv6 zone-id 우회 차단**:
  - `is_blocked_metadata_host`가 `%25eth0`/`%eth0` zone/scope 식별자를 제거한 주소 본체로 메타데이터 판정.
  - `validate_ai_base_url` 메타데이터 우회 테스트에 zone-id 변형 추가.
- **Phase 227 — Workspace·Script 저장소 동시성 직렬화**:
  - `workspace.rs`/`scripts.rs`의 save/delete read-modify-write를 뮤텍스로 직렬화.
- **Phase 228 — 컨텍스트 디렉토리 스캔 상한 실효성 수정**:
  - `context::append_dir_inner`가 `read_dir`를 `MAX_CONTEXT_DIR_ENTRIES + 1`개만 지연 수집하도록 변경(기존 전체 collect 후 truncate이던 문제 수정).
- **Phase 229 — 설정 저장소 동시성 보강**:
  - `embed::save_last_embed_key`가 `config_mutation_lock` 안에서 load-modify-save 수행.
  - `mcp.rs` 설정 변경(`save_mcp_server`/`delete_mcp_server`/`mcp_install_recommended`/`mcp_install_presets`)을 `MCP_CONFIG_LOCK`으로 직렬화.
- **Phase 230 — 민감 파일 판정 패턴 보강**:
  - `path_guard::is_sensitive_file`: `.envrc`, `.git-credentials`, `.pypirc`, `.htpasswd`, `.dockercfg`, `id_ed25519_sk`/`id_ecdsa_sk`, `credentials.*` 변형 추가.
  - `sensitive_file_판정` 회귀 테스트 갱신.
- **Phase 231 — Skills 저장소 동시성 직렬화**:
  - `SKILL_STORE_LOCK`으로 `skill_save`/`skill_delete`/`skill_record_use` read-modify-write 직렬화.
  - `find_relevant_skills` 임베딩 캐시 쓰기는 최신 store에 임베딩만 병합해 동시 저장 skill 유실 방지.
- **Phase 232 — Healing dataset export 경로 경계**:
  - `export_healing_dataset`의 사용자 지정 `output_path`를 홈 디렉터리 하위의 비민감·비심링크 파일로 제한(`resolve_export_path`).
  - 회귀 가드 1건 추가(기본 경로/홈 상대 경로/홈 밖·민감 파일 거부).
- **Phase 233 — 파일명 ADS/콜론 거부**:
  - ReAct `validate_safe_path`·`edit_apply::safe_path`가 최종 파일명에 `path_guard::validate_single_component` 적용(Windows ADS `file:stream`, `:` 등 거부).
  - 회귀 가드 추가(ReAct `evil.txt:stream`/`.git:stream`, edit_apply `evil.txt:stream`).
- **Phase 234 — 파일/폴더명 Windows 예약어·제어문자 거부**:
  - `path_guard::validate_single_component`에 제어문자, 후행 점/공백, Windows 예약 디바이스 이름(`CON`/`NUL`/`COM1`/`LPT1` 등, 확장자 포함) 거부 추가.
  - `single_component_거부` 테스트 확장.
- **Phase 235 — 상대 경로 구성요소 검증 강화**:
  - `path_guard::safe_relative_join`이 각 `Component::Normal` 세그먼트에 `validate_single_component` 적용(예약 이름/제어문자/후행 점·공백 거부).
  - `safe_relative_join_거부_traversal` 테스트 확장.
- **Phase 236 — SSH 인자 제어문자·key_path 검증**:
  - `validate_ssh_arg`에 `is_control()` 거부 추가, `validate_ssh_key_path`(빈 값/제어문자 거부) 추가 및 `spawn_ssh_pty`에서 검증.
  - `ssh_arg_구분자_공백_거부` 테스트 확장.
- **Phase 237 — 민감 디렉터리 컴포넌트 차단**:
  - `path_guard::is_sensitive_dir`/`has_sensitive_path_component` 추가(`.ssh`/`.aws`/`.kube`/`.docker`/`.gnupg`/`.azure`/`.gcloud` + 민감 파일명).
  - 컨텍스트 수집(`context.rs`)·ReAct `read_file`·`lum-mcp-server` `read_file`/`read_file_lines`에 적용.
  - 회귀 가드 1건 추가.
- **검증 기준**: `cargo test --no-default-features` 536 + 19, `npx vitest run` 2,198, Playwright 32/32, `tsc`/`lint`/`fmt`/`build`/`check:bundle`, `npm audit` 0, `npm run audit:rust` 신규 0, `npm run check:workflows`.

## Build & Dev Commands

```bash
npm install                          # 프론트엔드 의존성 설치
npm run tauri dev                    # 개발 모드 (Rust + Vite HMR, CPU 추론)
npm run tauri:dev:metal              # macOS Apple Silicon Metal 백엔드 (Xcode Metal Toolchain 필요: xcodebuild -downloadComponent MetalToolchain)
scripts/tauri-dev-cuda.bat           # Windows CUDA 백엔드 (MSVC env 자동 설정)
# Metal Toolchain 없는 macOS는 mlx_lm.server를 외부에서 띄우면 LUM이 xLLM 폴백으로 자동 호출.
# 예: pip install mlx-lm; mlx_lm.server --model mlx-community/Qwen2.5-Coder-7B-Instruct-4bit --port 8080
npm run tauri build                  # 프로덕션 빌드
npm run tauri build -- --features embedded-ai  # 임베디드 AI 추론 포함 빌드
```

## Testing Commands

```bash
npm test                     # Vitest 실행 (프론트엔드 단위/통합 테스트)
npx playwright test          # E2E 스모크 테스트 (Tauri invoke 모킹, Vite 서버 필요)
npx playwright test --ui     # E2E UI 모드
cd src-tauri && cargo test   # Rust 단위 테스트 실행
```

## Architecture

**Tauri v2 앱** — Rust 백엔드 + React/TypeScript 프론트엔드. 커스텀 타이틀바 (decorations: false).

### Backend (`src-tauri/src/`)
- **PTY 관리** (`lib.rs`): `HashMap`으로 탭/팬별 독립 PTY 세션. Phase 115 — `tauri-plugin-global-shortcut` 등록 + Quake Mode 단축키 핸들러(`Cmd/Ctrl+Shift+Space` → 윈도우 toggle + `quake_invoked` emit).
- **임베디드 AI** (`commands/mistralrs_inline.rs`): mistralrs 0.8.1 GGUF 인프로세스 추론. `OnceLock<Mutex<Option<LoadedState>>>` 핫스왑. LoRA 어댑터 지원 (`embed_load_lora`).
- **AI 라우팅** (`commands/ai.rs`): embedded → Ollama → xLLM HTTP → Gemini. `stream_ai_command` / `call_xllm` / `call_ai`. `active_file` 파라미터로 RAG 컨텍스트 자동 주입. Phase 115 — `stream_ai_command` 4분기마다 `ai_route_event` emit (Privacy Ledger 데이터 소스).
- **Ollama** (`commands/ollama.rs`): NDJSON 스트리밍 `/api/chat`. `ollama_base_url` + `ollama_model` config. `check_ollama_status` / `list_ollama_models`.
- **RAG** (`commands/rag.rs`): `index_project` / `search_codebase` / `rag_context_for_file` — 소스코드 청킹 + 임베딩 벡터 검색. `embed_auto`: Ollama → xLLM 폴백 자동 선택.
- **MCP** (`commands/mcp.rs`): stdio JSON-RPC, `~/.lum_mcp.json` 영속. 서버별 inner Mutex 동시성.
- **Worktree Squad** (Phase 116, `commands/squad.rs`): `squad_create / squad_list / squad_remove`. `~/.lum_squads/<id>` worktree + `lum-squad/<id>` 브랜치. 영속 `~/.lum_squads.json`. mistralrs 단일 인스턴스 공유 — N개 squad ReAct 직렬 실행 (다중 인스턴스는 향후).
- **Healing Dataset** (Phase 117, `commands/healing_dataset.rs`): `record_healing_decision / list_healing_dataset / export_healing_dataset / clear_healing_dataset`. `useAutoHealing.handleExecute`=approve, `clearHealing` w/ result=reject. JSONL append-only `~/.lum_healing_dataset.jsonl`. ChatML export(approve only)는 `~/.lum_healing_export.chatml.jsonl` — `mlx-lm lora` / `axolotl`로 로컬 LoRA fine-tune 직접 가능.
- **Persistent Memory Vault** (Phase 118, `commands/recall.rs`): history(명령) / healing(자동치유) / memory(일반) 3소스를 단일 시맨틱 검색 facade로 묶음. `recall_search(query, sources?, since_ms?, until_ms?)` — 쿼리 임베딩(embed_auto) + 소스별 cosine. `recall_forget(ids)` 단건/`recall_forget_before(ts_ms)` 시간기준 일괄 삭제(GDPR-style). `recall_stats` UI 메타정보. healing은 record당 즉석 임베딩 — 200건+ 시 캐싱 follow-up. 클라우드 제품은 데이터 보관정책상 영구 메모리 불가 — LUM의 가장 강한 모트 중 하나.
- **LoRA Forge** (Phase 119, `commands/lora_forge.rs`): Phase 117(수집)→118(검색)→119(학습) 루프의 마지막 고리. 사용자 healing 데이터셋으로 본인 모델을 직접 fine-tune. 외부 CLI(`mlx_lm`/`axolotl`)를 서브프로세스로 호출 — LUM은 오케스트레이션만. `lora_forge_runtimes`(Python `import` 검사로 감지) / `lora_forge_start(opts)`(미명시 dataset은 chatml 자동 export → spawn) / `lora_forge_cancel(run_id)`(`oneshot::Sender`로 kill 신호) / `lora_forge_list` / `lora_forge_remove` / `lora_forge_can_load`(adapter_config.json 존재 시 mistralrs 호환). 영속 `~/.lum_lora_runs.json` + `~/.lum_lora_runs/<id>/`. 진행률은 `lora_forge_progress {run_id, stream, line}` 이벤트로 라이브 emit, 완료 시 `lora_forge_status` + log_tail 영속. 클라우드 제품은 사용자 데이터로 학습 못 함 — Phase 119가 가장 강한 모트.
- **Auto-Learning Loop** (Phase 120, `commands/lora_forge.rs` 확장 + `commands::config::save_auto_lora_settings`): 117·118·119를 단일 자동 파이프라인으로 압축. `record_healing_decision(approve)` 시 `maybe_auto_train`을 fire-and-forget으로 호출 — 미학습 approve 카운트가 threshold 도달하면 `start_internal(is_auto=true, AutoMode)`로 spawn. 성공 시 `auto_train_cursor_ms`(ForgeStore의 root 필드)를 spawn 직전 timestamp로 advance — 다음 트리거 카운트의 기준. `auto_load=true`이고 `adapter_config.json`이 있으면 `try_auto_hot_swap`이 `embed_loaded_info()`로 현재 GGUF 키를 가져와 `embed_load_lora` 자동 호출. 동시 실행 가드는 `cancels()` HashMap이 비었는지 검사. 모든 단계는 `lora_forge_auto_event {phase, run_id?, ...}` 이벤트로 emit (starting/spawned/error/skipped/hot_swapped/hot_swap_failed). 설정은 `auto_lora_*` config 필드 — 기본 disabled(opt-in). 데모 가능한 단일 흐름: "AI가 내 승인을 보고 자동으로 학습한다".
- **Phase 121 — UI 정리·안정화·MCP↔ReAct**: (1) 툴바 16개 → 기본 8 + 고급 8(`AdvancedRow` 팝오버) — `toolbar_show_advanced` config로 인라인/접힘 토글, `save_toolbar_show_advanced` 커맨드. (2) `lora_forge.rs` 안정화: `lock_cancels()`/`lock_logs()` 헬퍼로 `Mutex` poison 회복, `auto_lora_timeout_secs`(기본 4시간) `tokio::select!`에 추가 — 폭주한 학습이 GPU 영구 점유 방지. (3) `react_agent.rs`에 MCP 도구 동적 주입: `mcp::list_enabled_servers()` + `enumerate_mcp_tools()` → `build_system_prompt(&[McpToolEntry])` — 활성 서버의 `tools/list` 결과를 시스템 프롬프트에 평탄 listing(`server/tool — desc`). 신규 `mcp` ACTION이 `app.state::<McpState>()` → `mcp::mcp_call_tool()` 직접 호출. 프롬프트 형식 불변 — ACTION 파서 그대로.
- **LAN LLM Discovery** (Phase 128, `commands/lan_discovery.rs`): UdpSocket connect 트릭으로 로컬 IPv4 + /24 prefix 추출 → 254 호스트 × 5 포트(11434/1234/8080/8081/5000) `buffer_unordered(200)` 동시 probe. TCP 250ms timeout으로 cull → HTTP fingerprint(`/api/tags`=Ollama, `/v1/models`=OpenAI 호환) 후 JSON 모양 검증으로 분류. 자동 스캔 X — 사용자가 XllmPanel에서 "검색" 버튼 트리거. "사용" 클릭 → `save_ollama_settings` 또는 `save_xllm_base_url` 즉시 저장. 자기 자신은 127.0.0.1로도 probe(자기 IP는 제외).
- **Skills 시스템** (Phase 127, `commands/skills.rs`): 사용자가 markdown 절차를 저장하면 다음 ReAct 호출 때 goal 단어와 트리거/이름/설명 overlap top-3을 시스템 프롬프트에 자동 주입. 저장 `~/.lum_skills.json` + `Mutex<Option<SkillStore>>` 캐시. CRUD/search 커맨드 + `find_relevant_skills(goal, limit)` 헬퍼는 react_agent의 `build_system_prompt`에서 호출. Hermes Agent의 agentskills.io와 결이 같음 — LoRA(weight)는 즉시 재사용 안 되지만 skill(prompt-level memo)은 즉시 효과. 두 시스템 직교.
- **Active Learning v2** (Phase 122, R&D §5.1, `commands/healing_dataset.rs`): reject 결정 시 `analyze_failure_reason`이 LLM(`call_xllm`)에 "왜 잘못된 제안인지 60자 한 줄"을 즉석 호출 → `HealingRecord.failure_reason: Option<String>` 필드(serde default + skip_serializing_if Option) 저장. `record_healing_decision`에서 embedding(118)과 reason(122)을 `tokio::join!`으로 병렬 호출 — wall time 두 배 안 됨. 8초 timeout 후 None. 80자 cap. `recall.rs`의 `healing_to_entry`가 reject snippet에 `Why rejected:` 줄과 metadata에 `failure_reason` 포함 — recall 검색 결과에 즉시 노출. UI(`HealingDatasetPanel`): reject 행 펼치면 amber 톤 "거부 사유" 카드. 향후 DPO/preference 데이터셋 export의 데이터 소스.
- **Phase 123 — Code Editing in ReAct** (`commands/react_agent.rs`): "읽고·실행"만 가능했던 ReAct를 "쓰기" 가능 코딩 에이전트로 격상. 신규 도구 3종 — `write_file({path, content, overwrite?})` (overwrite 기본 false, 기존 파일 거부 가드), `apply_patch({path, search, replace})` (search 매칭 0건/2건+ 모두 거부 — 모호성 방지, 1건만 적용), `delete_file({path})`. 모든 쓰기는 `validate_safe_path`로 정규화 — CWD 외부·`.git`/`node_modules`/`target`/`dist`/`build`/`.lum_*` prefix 모두 거부 (LLM 환각으로 시스템 파일 변경 방지). `MAX_STEPS` 15→25 (멀티파일 자가 수정 여유). 시스템 프롬프트에 코딩 워크플로우 명시 — "apply_patch 실패 시 컨텍스트 늘려 재시도", "변경 후 run_tests로 회귀 검증, 실패 시 OBSERVATION 분석 → 추가 apply_patch". 회귀 가드 13건 추가 (path traversal·금지 prefix·overwrite·매칭 모호성·parse_action 신규 형식). 클라우드 코딩 에이전트(Cursor·Codex) 대비 격차의 70% 회수.
- **Phase 123 2차 — 자동 백업·되돌리기** (`commands/react_agent.rs`): 모든 ReAct run의 쓰기 변경을 `~/.lum_react_backup/` 디렉터리에 디스크 백업. `react_agent_run` 시작 시 `init_react_backup`으로 기존 백업 dir 통째 삭제 후 재생성 — 단순함 우선, 마지막 1개 run만 보관(동시 실행은 squad worktree로 격리). `track_pre_write(abs_path)`가 쓰기 도구 직전 호출 — 같은 파일 N회 수정해도 첫 원본만 보존(`BackupEntry::Original`/`Created` 두 마커). `react_agent_undo` Tauri 커맨드 신규 → 한 번 호출로 신규 파일 일괄 삭제 + 수정/삭제 파일 일괄 복원 + 백업 dir 폐기. `UndoReport { restored, removed, errors }` 반환. 활성 백업 없으면 도구는 noop으로 동작 — 단위 테스트가 글로벌 state를 건드리지 않고 자동 격리. 신규 `file_change` ReactEvent kind — 쓰기 도구 성공 시 `{path, tool}` emit해 프론트가 변경 파일 리스트 누적. 백업 시나리오 회귀 가드 9건(신규/수정/삭제/혼합/N회/미활성/이중 undo/tracked_changes×2). e2e mock LLM 시뮬레이션 6건(완주·자가복구·반복차단·멀티스텝·즉답·max_steps).
- **Phase 123 3차 — 위험도 분류·사후 승인 UI** (`commands/react_agent.rs` + `hooks/useReactAgent.ts` + `components/ReactAgentPanel.tsx`): 변경 파일을 즉시 시각화·일괄 승인/거부. `ChangeRisk { Low, Medium, High }` enum + `classify_change_risk(rel_path)` — High(Cargo.toml/package.json/tsconfig·`.env*`·`scripts/`·`.github/`), Low(`tests/`·`.test.*`·`.spec.*`·`_test.rs/go/py`·`e2e/`), Medium(기본). 백슬래시·대소문자 정규화. `react_agent_changes` Tauri 커맨드 → `Vec<ChangeInfo { path, rel_path, kind, risk }>` 반환 (Created/Modified/Deleted 자동 분류 — `Original` 백업 후 파일 존재 여부로 modify vs delete 구분). 프론트 `useReactAgent` 훅 확장: `changes`/`undoing`/`undoReport` 상태 + `undo()` 메서드 + `file_change` 이벤트 시 `refreshChanges()` 자동 트리거. `ReactAgentPanel`에 변경 파일 섹션(파일 종류 아이콘 + Low/Med/High 배지 + 상대 경로 + tooltip) + "변경 되돌리기" 버튼(완료/에러/취소 시에만 노출, undoing 중 disabled) + UndoReport 결과 라인. 위험도 회귀 가드 8건(High 매니페스트/env/CI dir, Low 테스트, Medium 일반, 백슬래시·대소문자, 미활성 빈 벡터, kind 분류, 위험도 혼합).
- **Phase 124 — 자연어 코딩 의도 자동 라우팅** (`utils/inputRouter.ts`): Warp 수준 바이브코딩 UX 도입. `detectCodingIntent(text)` — 한/영 동사·명사 결정적 매칭(`수정/추가/구현/리팩터` × `함수/파일/코드/버그`, `fix/add/refactor/write` × `function/file/code/bug`). 동사 ≥1 AND 명사 ≥1 → `routeInput`이 자동 `agent` 반환 → ReAct 루프 자동 발동. 명시적 prefix(`>>`/`!`/`@`/`#`/`?`)·셸 명령은 항상 우선. 영어는 word boundary + plural 폴백(`\bnoun s?\b`), 한국어는 substring(활용 다양). 보수적 디자인 — 동사·명사 한쪽만 있으면 ai 폴백(false positive 회피). 잘못 잡혀도 Phase 123 2차/3차 안전망(자동 백업 + undo + 위험도 분류)이 1초만에 복구. 회귀 가드 24건(한/영 양성 10건 + 음성 5건 + 우선순위 3건 + detectCodingIntent 단위 6건).
- **Phase 125 1차 — Multi-Backend 라우팅 prefix** (`utils/inputRouter.ts`): AI 백엔드들(임베디드 mistral.rs / 외부 Ollama / 외부 xLLM HTTP / Gemini API)은 자원이 다르므로 공존 — 사용자가 작업별로 골라 쓰도록 prefix 도입. `AiBackend = "local" | "ollama" | "xllm" | "gemini"` 타입 + Route의 `ai`/`agent`에 `backend?: AiBackend` 필드. `@local`(=`@embedded`) / `@ollama` / `@xllm`(`@sglang` alias) / `@gemini`(=`@cloud`) prefix 파싱 — 첫 토큰이 backend 키워드면 backend 강제 + 나머지 텍스트는 `detectCodingIntent`로 agent/ai 자동 분류. 첫 토큰이 backend 키워드 아니면 기존 `@` 동작(=강제 AI 챗) 보존. backend 미지정 시 기존 fallback chain(embedded → ollama → xllm → gemini)이 그대로. 회귀 가드 9건(4 backend × 양성·음성 + alias + 단독 토글 + 비-backend `@` 보존 + 대소문자). Rust `stream_ai_command` backend 인자 forwarding + UI chip 토글 + 자동 라우팅 정책은 2~3차로 분리.
- **lum-mcp-server** (`src/bin/lum-mcp-server.rs`): 독립 실행 MCP 서버 바이너리 — 외부 LLM agent가 LUM 도구 직접 호출.
- **Cargo features**: `embedded-ai` — mistralrs 포함 (기본 빌드 제외, ~150MB 절감). Platform별 조건: Windows/Linux = CUDA, macOS = Metal.
- **주요 커맨드**: `spawn_pty`, `write_to_pty`, `stream_ai_command`, `generate_embedding`, `embed_load_gguf`, `embed_load_lora`, `embed_unload`, `load_config`, `save_config`, `index_project`, `search_codebase`, `rag_context_for_file`, `pick_gguf_file`, `pick_model_dir`.

### Frontend (`src/`)
- **App.tsx**: 메인 레이아웃 (~370줄). 커스텀 훅으로 상태 위임.
- **커스텀 훅** (`src/hooks/`):
  - `useTabManager` — 탭/팬 상태 + 세션 저장/복원 (`~/.lum_session.json`, 1초 디바운스)
  - `useAutoHealing` — 터미널 출력 에러 감지 → AI 분석 → 안전도 배지 → PTY 실행
  - `usePanelVisibility` — 모달·사이드패널 show/hide 상태 일괄 관리
  - `useUpdateCheck` — GitHub Releases API 버전 비교 + `tauri-plugin-updater` 기반 업데이트
  - `useCommandBlocks` — OSC 133 파싱, 커맨드 블록 히스토리
  - `useSshProfiles` — SSH 프로필 저장/불러오기 (`~/.lum_ssh_profiles.json`)
  - `usePrivacyLedger` (Phase 115) — `ai_route_event` 누적 → 백엔드별 호출 통계 + on-device 여부
  - `useSquads` (Phase 116) — Worktree Squad CRUD 래퍼 + 새 탭에서 worktree 열기
  - `useRecall` (Phase 118) — recall_search/forget/stats 래퍼 + AI 챗 주입 콜백
  - `useLoraForge` (Phase 119/120) — lora_forge_* 래퍼 + 라이브 로그 버퍼(`liveLogs[run_id]`, 200줄 cap) + 이벤트 구독. Phase 120 확장: `autoStatus` / `autoEvents`(20개 cap) / `saveAutoSettings` / `dismissAutoEvent` + `lora_forge_auto_event` 구독
- **shadcn/ui** (`src/components/ui/`): Button, Dialog, AlertDialog, Command (cmdk), Input, Label, Switch, Tooltip, Textarea, Slider, Select, **ToolbarIconButton** — 모든 모달/폼 컴포넌트가 Radix 기반.
- **PrivacyLedgerBadge** (Phase 115, `src/components/PrivacyLedgerBadge.tsx`): 헤더 좌상단 배지 — `100% On-Device` / `Cloud N%` 표시, 클릭 시 백엔드별 호출수·평균 latency·최근 호출 popover.
- **ToolbarIconButton** (`src/components/ui/toolbar-icon-button.tsx`): 헤더 툴바 전용 — Tooltip + kbd 단축키 힌트 + `aria-pressed` active state + badge dot + `tone` variant(accent/cyan). `ToolbarSeparator`로 그룹 구분.
- **WarpInputBar** (`src/components/WarpInputBar.tsx`): 입력 라우팅 — `!`=shell강제 / `@`=AI강제 / `#`=AI명령어제안 / `?`=설명 / `>>`=에이전트 / 기본=inputRouter 자동 판별.
- **AIBlockStream** (`src/components/AIBlockStream.tsx`): 인라인 마크다운 스트림 렌더. EditBlockCard(SEARCH/REPLACE) + ToolCallCard(MCP) + TestResultCard 체인.
- **ErrorBoundary** (`src/components/ErrorBoundary.tsx`): 터미널·패널 크래시 격리.
- **E2E 테스트** (`e2e/`): Playwright 스모크 테스트 5개. `e2e/setup/tauri-mock.ts`.
- **영속성**: `.lum_session.json`, `.lum_config.json`(Phase 120: `auto_lora_*` 필드 추가), `.lum_code_index.json`, `.lum_ssh_profiles.json`, `.lum_mcp.json`, `.lum_squads.json`, `.lum_healing_dataset.jsonl`, `.lum_lora_runs.json`(Phase 120: `auto_train_cursor_ms` 필드 추가) + `.lum_lora_runs/<id>/`, `.lum_react_backup/`(Phase 123 2차 — ReAct run의 쓰기 변경 백업, 매 run 시작 시 재생성).

## Tech Stack

- **Rust**: Tauri v2, portable-pty, mistralrs 0.8.1, mistralrs-core 0.8.1, tauri-plugin-updater, tauri-plugin-dialog, tauri-plugin-opener, ignore, reqwest, futures-util, nvml-wrapper (Windows/Linux)
- **Frontend**: React 19, TypeScript, Tailwind CSS v4, shadcn/ui (Radix), cmdk, framer-motion, Vitest, Playwright, react-markdown, react-resizable-panels, react-virtuoso, PrismJS
- **AI**: mistralrs 임베디드 GGUF/LoRA (Metal Toolchain 필요한 macOS 환경) + 외부 MLX-LM/Ollama OpenAI 호환 서버(`xllm_base_url` config) + Gemini Cloud API 폴백. macOS에서 Metal Toolchain 없으면 `mlx_lm.server --model <id> --port 8080` 실행 → LUM이 자동 호출.
- **외부 MCP 클라이언트 연동**: `lum-mcp-server` 바이너리(stdio MCP, 7개 도구) — Codex Desktop / CrewAI 등 외부 agent가 LUM 도구 호출 가능 (LUM 본체는 Python 의존성 없음)

## Key Conventions

- 한국어 응답, 한국어 주석 필수.
- TDD 준수: 핵심 로직(`src/utils.ts`, `lib.rs`) 변경 시 테스트 코드 확인.
- AI 워크플로우: AI가 제안한 액션을 UI에서 승인 후 단계별 실행.
- shadcn 컴포넌트: `src/components/ui/`에 추가, LUM 다크 팔레트 (`#0d1117`, `--accent`, `--dim`) 유지.
- mistralrs MoE 모델은 partial offload 미지원 (candle 한계) — dense 모델만 사용.
- SSD(Speculative Decoding): draft 모델은 메인의 1/5 이하 크기여야 가속 효과 있음.
- **UI 디자인 시스템 (Phase 78)**: 헤더 툴바는 `ToolbarIconButton` + `ToolbarSeparator`로 그룹화(파일/AI/시스템). 모든 모달은 shadcn `Dialog` 사용 — 자체 백드롭 금지. 타이포 magic-pixel(`text-[10/11px]`) 대신 Tailwind 토큰(`text-xs`/`text-sm` + `font-medium`/`font-semibold`) 사용. 패널·배너 진입/이탈은 framer-motion `AnimatePresence` + `motion.div`. 모든 인터랙티브 요소에 `focus-visible:ring-1 focus-visible:ring-ring`. 토글 버튼은 `aria-pressed` 필수.
- **Privacy Ledger (Phase 115)**: AI 라우팅을 가시화. `stream_ai_command` 분기마다 `ai_route_event { backend, online, model, prompt_chars, latency_ms, ts_ms }` emit. loopback URL은 offline, 그 외는 online으로 분류 (LAN도 보수적으로 online). 비스트리밍 경로(`call_xllm`/ReAct/git)는 향후 페이즈에서 확장.
- **Quake Mode (Phase 115)**: `tauri-plugin-global-shortcut`. macOS=`Cmd+Shift+Space`, 그 외=`Ctrl+Shift+Space`. 가시+포커스면 hide, 아니면 show+focus+`quake_invoked` emit → 프론트가 AI 바 자동 오픈.
- **Worktree Squad (Phase 116)**: `git worktree add ~/.lum_squads/<id> -b lum-squad/<id> <base>`. `addTab({cwd, title})` 옵션으로 새 탭이 worktree에서 PTY 시작. squad 제거는 `worktree remove --force` + `branch -D` 후 디렉터리 정리.
- **Healing 학습 루프 (Phase 117)**: `useAutoHealing`이 승인/거부 결정마다 `record_healing_decision`. dataset은 append-only JSONL, ChatML export 시 approve만 포함. LUM은 데이터 수집 + 변환만 — 실제 LoRA 학습은 외부 도구(`mlx-lm lora`, `axolotl`)에 위임 (가벼운 핵심 + 학습 인프라 선택의 자유).
- **Persistent Memory Vault (Phase 118)**: 3소스 ID 형식 `<source>:<key>` (history/healing/memory). 쿼리 임베딩 1번 + 각 record 임베딩과 cosine. healing은 record 임베딩 미저장 → 검색 시 즉석 embed_auto. 점수 임계 0.25 (history.rs와 통일). "잊혀질 권리" 액션은 `recall_forget` (단건 ids) / `recall_forget_before` (ts_ms 이전 일괄).
- **LoRA Forge (Phase 119)**: 외부 CLI를 서브프로세스로 orchestrate — LUM은 학습 엔진을 번들링하지 않음(가벼운 핵심 + 사용자가 학습 도구 선택의 자유). 런타임 감지는 `python3 -c "import mlx_lm"` / `import axolotl` (Python 모듈 임포트 가능 여부, `which` 보다 정확). spawn 시 stdout/stderr 줄단위로 `lora_forge_progress` emit + 메모리 ring buffer(80줄) → finalize 시 영속 `log_tail`로 flush. 취소는 `tokio::sync::oneshot` + `child.start_kill()`. mlx-lm 어댑터는 mistralrs LoRA 로더와 형식이 달라 직접 로드 불가(별도 변환 필요) — `lora_forge_can_load`가 `adapter_config.json` 존재 검사로 호환성 판정. axolotl은 `chat_template: chatml`로 healing export와 직접 호환되는 yaml을 자동 생성.
- **Auto-Learning Loop (Phase 120)**: 자동 학습은 **opt-in** — 사용자 명시 활성화 + 베이스 모델 설정 시에만 트리거. cursor 의미론은 "이 ts_ms 이후 approve된 record는 미학습" — 학습 spawn 직전의 `now_ms()`를 candidate로 두고 **성공 완료 시에만** advance(실패는 그대로 → 다음 approve에 다시 시도). hot-swap은 mistralrs LoRA 로더 호환(`adapter_config.json`)일 때만 실행 — mlx-lm 어댑터는 `skipped` 이벤트로 알림(향후 변환기 필요). `start_internal(is_auto, AutoMode)`로 user/auto 분기 — `lora_forge_start`는 `lora_forge_start(...)` Tauri 커맨드만 노출, auto는 `maybe_auto_train`을 통해서만.
- **Code Editing 안전 모델 (Phase 123)**: ReAct 쓰기 도구는 `validate_safe_path`(부모 canonicalize + cwd prefix 검사 + 금지 prefix·`.lum_*` 거부)를 단일 게이트로 사용 — 신규 파일도 검증되도록 부모 디렉터리만 canonicalize하고 파일명은 그대로 결합. `apply_patch`는 search 매칭이 정확히 1회일 때만 적용(0건/2건+ 모두 오류) — LLM이 더 큰 컨텍스트로 재시도하도록 강제. `write_file`은 기본 비파괴 — 기존 파일은 `overwrite=true` 명시 필요.
- **자동 백업·되돌리기 (Phase 123 2차)**: ReAct 쓰기 도구가 `track_pre_write`로 변경 직전 원본을 `~/.lum_react_backup/<rel_path>`에 사본 — 같은 파일 N회 수정해도 첫 원본만 보존. `react_agent_run` 시작 시 `init_react_backup`이 기존 백업 dir을 통째 삭제 후 재생성 → 마지막 1개 run만 보관(동시 실행은 squad worktree로 격리됨). `react_agent_undo`로 한 번에 신규 파일 삭제 + 수정/삭제 파일 복원. **활성 백업이 없으면 `track_pre_write`는 noop** — 단위 테스트는 init 호출 없이 도구만 사용해 글로벌 state 건드리지 않고 격리. 멀티스레드 fs race 방지: `TempDir`이 RAII로 `BACKUP_TEST_LOCK` 잡음 → 모든 fs/도구 테스트 자동 직렬화 (개별 테스트에 lock 추가 안 함).
- **위험도 분류·사후 승인 UI (Phase 123 3차)**: ReAct가 변경한 파일은 항상 적용되되(매 도구마다 승인 X — UX 폭증), 끝난 후 사용자에게 **사후 일괄 표시**. 위험도는 경로 패턴만으로 결정(LLM 호출 없음 — 결정적·즉시): High=빌드/설정 매니페스트·`.env*`·`scripts/`·CI dir, Low=테스트, Medium=기본. `rel_path`는 항상 슬래시 정규화 + 소문자 비교 — Windows/macOS/Linux 동일 분류. 사용자 결정은 단순 — "변경 되돌리기"(전체 일괄) 또는 그대로 두기. 개별 파일 거부는 후속 페이즈(작업당 한 번에 하나씩 결정하지 말 것 — 사용자 인지 부하 방지).
