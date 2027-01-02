# 보안 정책 / Security Policy

LUM은 로컬 우선(local-first) 데스크톱 애플리케이션입니다. 이 문서는 LUM이 지키는 **보안 불변식**, 사용자가 알아야 할 **운영 가이드**, 그리고 아직 해결되지 않은 **알려진 한계**를 정리합니다.

- 대상 버전: `main` 브랜치 최신 + 최근 릴리스
- 지원 플랫폼: Windows, macOS, Linux (Tauri v2 데스크톱 빌드)
- 호스팅 서비스 없음: LUM은 사용자 기기에서만 실행되며 텔레메트리를 수집하지 않습니다.

> English summary: LUM is a local-first terminal. LLM output and repository contents are treated as untrusted. File writes are confined to the workspace, cloud calls require explicit opt-in with secret redaction, MCP tools are allowlisted per `server/tool`, settings are written atomically, and the in-app updater has been removed in favor of manual GitHub release downloads. Report vulnerabilities privately via GitHub Security Advisories.

---

## 1. 위협 모델

LUM의 신뢰 경계는 다음 전제를 따릅니다.

| 대상 | 신뢰 수준 | 의미 |
|------|-----------|------|
| 사용자 입력(터미널 명령) | 신뢰 | 사용자가 직접 실행하는 셸 명령은 제한하지 않음 |
| LLM 응답(로컬/클라우드) | **비신뢰** | 프롬프트 인젝션으로 임의 도구 호출을 시도할 수 있음 |
| 저장소 파일/터미널 출력 | **비신뢰** | 악성 README·로그가 AI 컨텍스트에 섞일 수 있음 |
| AI 백엔드 URL/모델 파일 | 사용자 설정 | 사용자가 지정하지만 스킴·주소는 검증함 |
| MCP 서버 도구 | **비신뢰** | 승인된 서버/도구만 호출 가능 |

**범위 안(in scope)**: LLM이 유발하는 파괴적 파일 변경·경로 탈출, SSRF, 클라우드 전송 시 시크릿 유출, MCP 권한 과다, 저장 파일 무결성, 터미널/마크다운 출력을 통한 IPC 남용.

**범위 밖(out of scope)**: 이미 침해된 OS 계정, 물리적 접근, 사용자가 직접 승인한 위험 작업의 결과, 서드파티 모델 파일(GGUF/LoRA) 자체의 악의성.

---

## 2. 보안 불변식 (코드로 강제)

### 2.1 파일 경로 경계

AI 에이전트(ReAct)의 쓰기 도구는 `validate_safe_path`를 단일 게이트로 사용합니다 (`src-tauri/src/commands/react_agent.rs`).

- `cwd`를 canonicalize한 뒤 **그 하위 경로만** 허용 (`..` 정규화 후 prefix 검사).
- 신규 파일도 검증되도록 **부모 디렉터리만** canonicalize하고 파일명은 그대로 결합.
- 마지막 컴포넌트가 심볼릭 링크면 거부 — 링크를 통한 외부 쓰기 차단.
- 최종 파일명에도 `path_guard::validate_single_component`를 적용해 Windows ADS(`file:stream`), `:`·제어문자·`.`/`..`·후행 점/공백·Windows 예약 이름(`CON`, `NUL.txt`, `COM1` 등)을 ReAct·`edit_apply` 쓰기 경로와 모델 폴더 삭제 경로에서 거부합니다.
- HF 파일 경로·manifest 상대 경로를 결합하는 `safe_relative_join`도 각 경로 구성요소에 `validate_single_component`를 적용해 예약 이름·제어문자·후행 점/공백을 거부합니다.
- 금지 prefix: `.git`, `node_modules`, `target`, `dist`, `build` 및 `.lum_*` 내부 데이터 경로.
- 민감 파일(`.env`, `.env.*`, `.envrc`, `id_rsa`, `id_*_sk`, `*.pem`/`*.key`/`*.p12`/`*.pfx`, `credentials`/`credentials.*`, `.npmrc`, `.pypirc`, `.git-credentials`, `.htpasswd`, `.dockercfg` 등)은 `read_file`뿐 아니라 **쓰기/패치/삭제 도구도 거부**합니다(`path_guard::is_sensitive_file`). `.env.example`/`.env.sample`/`.env.template` 템플릿은 허용됩니다.
- `.ssh`·`.aws`·`.kube`·`.docker`·`.gnupg`·`.azure`·`.gcloud` 같이 자격증명 저장소로 쓰이는 민감 디렉터리 컴포넌트도 `path_guard::has_sensitive_path_component`로 차단해 컨텍스트·ReAct `read_file`·`lum-mcp-server` 읽기에서 제외합니다.
- 공용 가드(`src-tauri/src/path_guard.rs`)는 읽기 컨텍스트·MCP·SSH 등 다른 경로에도 동일한 경계를 적용합니다.

RAG 컨텍스트(`rag_context_for_file`)는 `.env`·키 파일 등 민감 파일을 제외하고 파일당 2MB 상한을 둡니다.

HF 모델 다운로드(`commands/models.rs`·`commands/mistral_setup.rs`)도 HF API가 반환한 파일 경로를 쓰기 전에 검증해 `..`/절대경로/백슬래시/드라이브·ADS 경로가 모델 디렉터리 밖을 쓰지 못하게 합니다. `path_guard::prepare_child_dir`는 모델 폴더가 심볼릭 링크면 거부하고 canonicalize 결과가 모델 루트 하위인지 재확인하며, `safe_relative_target_within`은 기존 하위 구성요소의 심볼릭 링크를 거부합니다. SCIP 인덱스도 `<workspace>/.lum_scip/<language>`을 같은 헬퍼로 준비해 `.lum_scip`/언어 폴더 symlink 탈출 시 외부에 인덱스를 쓰지 않고, 안전하지 않으면 `index_exists`를 false로 보고합니다.

공용 `fs_atomic::read_text_limited`는 상한+1바이트만 읽어 metadata 검사 후 읽기(TOCTOU)나 크기 검사 전 전체 읽기로 인한 OOM을 막습니다. RAG 인덱싱·`rag_context_for_file`(2MB), 호출 그래프/repo map 파싱(500KB), 컨텍스트 수집(2MB/1.2MB), ReAct `read_file`(8MB), `lum-mcp-server` `read_file`/`read_file_lines`(8MB), 음성 전사/Whisper 출력 파일(1MB)에 적용됩니다.

AI 컨텍스트 수집(`commands/context.rs`)도 민감 파일(`.env`, `credentials*`, 키 파일 등)을 `path_guard::is_sensitive_file`로 제외하며, 디렉토리 스캔은 최대 5000개 항목·깊이 32로 제한합니다. Markdown 미리보기(`read_text_file`)도 민감 파일과 심볼릭 링크를 거부합니다.

### 2.2 AI 실행 게이트

- **Plan 모드**: 읽기/분석만 허용. 쓰기 도구와 `shell` 실행은 승인 후 Act 모드에서만 가능.
- **리뷰 모드(review)**: 읽기 전용. 쓰기·셸·MCP 호출 차단.
- **Act 모드**: `react_tool_whitelist`에 포함된 도구만 실행.
- **데스크톱 제어**(스크린샷/입력): `react_desktop_tools_enabled` opt-in + Act 모드에서만 노출.
- **셸 명령 안전 게이트**: ReAct `shell`/`run_tests` 실행 전 `sandbox::verify_command_safety`가 명령을 검사합니다.
  - `Blocked`/`Dangerous` 등급은 자동 실행을 거부하고 사용자가 터미널에서 직접 실행하도록 안내합니다. `Safe`/`Warning`만 실행됩니다.
  - 공백 정규화 + `;`/`&&`/`||`/`|` 세그먼트 분해 후 구조적 검사: `rm` 플래그 재배열(`-fr`, `-r -f`, `--recursive --force`) 및 치명적 대상(`/`, `~`, `$HOME`, 시스템 디렉터리), fork bomb, 블록 디바이스 직접 쓰기, 원격 스크립트 파이프→셸(`curl | bash`, `bash <(curl ...)`), PowerShell 인코딩 실행(`-enc`)·루트 재귀 삭제, 시스템 전원 제어.
  - `chmod` 변형 검사: 재귀 `chmod`의 치명적 대상(`/`, `/etc` 등)은 차단, `0777`/`666`/`a+rwx`/`o+w` 같은 월드 쓰기 권한 부여는 위험으로 분류.
  - 디스크 파괴 도구(`wipefs`, `blkdiscard`, `sgdisk`, `sfdisk`, `parted`, `fdisk`, `mkswap`, `shred`)가 `/dev/sd*`·`/dev/nvme*` 등 블록 디바이스를 대상으로 하면 차단, 일반 파괴 사용은 위험으로 분류(`fdisk -l`/`parted --list` 조회는 허용).
- **보이스 훅 안전 게이트**: `LUM_VOICE_START_CMD`/`LUM_VOICE_STOP_CMD` 환경변수 명령도 `sandbox::verify_command_safety`를 통과해야 실행됩니다(`Blocked`/`Dangerous` 차단, `LUM_VOICE_ERROR::HOOK_COMMAND_BLOCKED::`).
  - 스크립트 훅은 `~/.lum_whisper` **바로 아래의 실제 파일**만 허용합니다. 심볼릭 링크로 디렉터리 밖을 가리키거나 하위 디렉터리 파일을 실행하려 하면 거부합니다.
  - `LUM_WHISPER_CPP_CMD` 전사 명령도 같은 `run_shell_capture` 안전 게이트를 거칩니다(`Blocked`/`Dangerous`는 `COMMAND_BLOCKED`).
  - 보이스 훅 명령·스크립트·`whisper-cli` 실행은 stdout/stderr를 각각 1MB 상한으로 스트리밍 수집(`process_io::output_capped_tokio`)하고, 타임아웃 시 `start_kill` + `kill_on_drop`으로 자식 프로세스를 정리합니다.
- **테스트 명령 안전 게이트**: `test_runner`의 자동 감지(`package.json` `scripts.test`)와 사용자 지정 `run_tests` 명령도 같은 `sandbox::verify_command_safety`를 통과해야 합니다. 악성 `"test"` 스크립트(`rm -rf /`, `curl ... | bash` 등)는 자동 감지에서 제외되고, 지정 명령이 차단 등급이면 `Security` 오류로 실행을 거부합니다.
  - 테스트 출력은 stdout/stderr 각각 1MB 스트리밍 상한으로 버퍼링한 뒤 tail 8KB만 반환해 대용량 출력으로 인한 메모리 소진을 방지합니다.
- ReAct `list_dir` 관찰은 최대 2000개 항목·256KB만 수집한 뒤 4000자로 truncate해 거대한 디렉토리에서 메모리/LLM 컨텍스트가 폭증하지 않게 합니다.
- ReAct 셸 명령과 LoRA 학습 프로세스는 `kill_on_drop(true)`를 적용해 task/future가 드롭될 때도 자식 프로세스가 남지 않게 합니다(타임아웃/취소 시 `start_kill`+`wait`와 병행).
- 모든 도구 실행은 사용자 승인 흐름을 전제로 하며, 실행 전 취소 플래그를 확인합니다.

### 2.3 MCP 최소 권한

- MCP 호출은 `mcp:<server>/<tool>` 단위 화이트리스트로 검사합니다.
- `"mcp"` 단독 승인은 하위 호환용이며, 가능한 한 `mcp:server/tool` 형태를 사용하세요.
- 활성화된 서버의 도구만 시스템 프롬프트에 나열되고 호출됩니다.
- MCP 서버 인자·SSH 인자는 셸 인젝션을 막기 위해 검증/인용됩니다. SSH `username`/`host`는 공백·모든 제어문자·`-` 시작·`@`·`/`·`\`를 거부하고, `key_path`도 빈 문자열/제어문자를 거부합니다.
- MCP stdout 한 줄은 8MB, stderr 한 줄은 16KB 상한으로 읽고 stderr는 최근 20줄만 보관합니다. `~/.lum_mcp.json` 로드도 4MB 상한을 둡니다.
- `lum-mcp-server` 바이너리는 stdin 요청 한 줄을 16MB 상한(`read_line_capped`)으로 읽고, `list_directory` 응답은 최대 2000개 항목·512KB로 제한합니다.
- 추천 MCP 서버 설치 시 실행 파일 확인(`command_exists`)은 `output_capped_tokio`로 5초 타임아웃·64KB 출력 상한을 적용해 비정상 실행 파일이 UI를 무한 대기시키지 않게 합니다.

### 2.4 클라우드 전송 동의 + 시크릿 마스킹

- `cloud_consent`는 **opt-in, 기본 false**입니다. false면 Gemini 호출을 거부합니다 (`src-tauri/src/commands/config.rs`).
- Gemini 전송 전 `redact_secrets`가 다음을 마스킹합니다 (`src-tauri/src/commands/ai.rs`):
  - API 키 형태(`sk-`/`sk_live_`/`sk_test_`/`rk_live_`/`rk_test_`, `ghp_`/`gho_`/`ghu_`/`ghs_`/`ghr_`/`github_pat_`, `glpat-`, Slack `xox*`, Google `AIza`, AWS `AKIA`/`ASIA`, HF `hf_`, npm `npm_`, PyPI `pypi-`, DigitalOcean `dop_v1_`/`doo_v1_` 등)
  - JWT(`eyJ...` 3-part base64url)
  - PEM 블록(`-----BEGIN ... PRIVATE KEY-----`)
  - `Authorization: Bearer ...` / `Basic <base64>` (일반 문장 "basic authentication"은 보존)
- Healing 데이터셋 저장/내보내기/외부 분석 전에도 동일한 스크러빙을 적용합니다.
- AI 라우팅은 Privacy Ledger(`ai_route_event`)로 백엔드별 호출을 가시화합니다.

### 2.5 SSRF·URL 검증

`validate_ai_base_url`이 xLLM/Ollama/skills 등 사용자 설정 URL에 적용됩니다.

- `http`/`https`만 허용 (파일·gopher 등 차단).
- 클라우드 메타데이터/특수 주소 차단: IPv4 link-local(`169.254.0.0/16`)·unspecified(`0.0.0.0`)·Alibaba 메타데이터(`100.100.100.200`), IPv6 link-local(`fe80::/10`)·AWS 메타데이터(`fd00:ec2::/32`)·unspecified(`::`), IPv6 zone/scope 식별자(`%25eth0`/`%eth0`) 제거 후 검사, 그리고 IPv4-mapped/compatible IPv6·후행 점·10진/16진 IPv4 표기까지 정규화해 검사합니다. 메타데이터 도메인(`metadata.google.internal`, `metadata.goog`, `instance-data.ec2.internal` 등)도 차단합니다.
- loopback/LAN 서버는 허용하되, 잘못된 URL은 기본값으로 폴백합니다.
- 모든 AI 백엔드·임베딩 HTTP 클라이언트는 `http_client::ai_client_builder`를 사용해 리다이렉트를 따르지 않습니다(`redirect(Policy::none())`) — 초기 URL 검증 후 악성 백엔드가 302로 클라우드 메타데이터/내부 주소를 호출하게 하는 SSRF 우회를 차단합니다.
- LAN LLM 검색은 사용자가 버튼을 눌렀을 때만 수행되며, 감지된 로컬 IPv4가 RFC1918 사설 대역(`10/8`, `172.16/12`, `192.168/16`)일 때만 해당 `/24`에 짧은 타임아웃으로 probe합니다. 공인 IP 인터페이스에서는 검색을 거부합니다.
  - probe 클라이언트는 리다이렉트를 따르지 않고(`Policy::none()`), 시스템 프록시를 무시하며(`no_proxy()`), 응답 본문을 1MB로 제한합니다 — 악성 LAN 호스트의 메타데이터 리다이렉트/대용량 응답 차단.
- Whisper 모델 다운로드(`audio::ensure_native_whisper_model`)는 HTTPS만 허용하고 리다이렉트는 HTTPS + 비메타데이터 호스트로 최대 5회만 추적합니다. 연결/읽기 타임아웃(15초/30초)과 응답 **4GiB 상한**(Content-Length + 스트림 누적 검사)을 적용해 http 다운그레이드·메타데이터 SSRF·무한 다운로드를 차단합니다.
- 공용 `http_client::https_redirect_policy`(HTTPS + 비메타데이터 호스트, 횟수 제한)를 HF 모델 다운로드/상태 확인(`models.rs`, `mistral_setup.rs`)과 업데이트 확인(`updater.rs`)에도 적용했습니다. HF 다운로드는 연결 30초/읽기 60초 타임아웃, HF API JSON 응답은 8MB, GitHub Releases API 응답은 512KB 스트리밍 상한(`read_json_limited`)을 둡니다.
- AI 백엔드 응답에도 상한을 둡니다: 비스트리밍 JSON(Ollama/xLLM/Gemini/임베딩/모델 목록)은 `read_json_limited` 8MB, 오류 본문은 64KB(`read_error_body_limited`), SSE 스트림은 누적 16MB·줄 버퍼 64KB(`account_stream_bytes`)로 제한해 악성/오작동 서버의 무한 스트림·대용량 응답으로 인한 메모리 소진을 막습니다.

### 2.6 저장 무결성

- 설정·메모리·히스토리·LoRA·RAG·세션·워크스페이스·스크립트 저장은 `src-tauri/src/fs_atomic.rs`를 사용합니다.
- 임시 파일에 쓰고 `fsync` 후 `rename`으로 교체 — 부분 기록/손상 방지.
- `~/.lum_mcp.json`(MCP 환경 토큰 포함 가능), `~/.lum_skills.json`, `~/.lum_ssh_profiles.json`, `~/.lum_squads.json`도 `atomic_write`로 저장하고, LoRA 실행 디렉터리·`config.yaml`은 Unix 0700/0600을 적용합니다. `~/.lum_config.json` 변경(임베디드 마지막 키 저장 포함)은 `config_mutation_lock`, MCP 설정 변경은 `MCP_CONFIG_LOCK`으로 read-modify-write를 직렬화합니다.
- LoRA run의 `output_dir`은 `lora_forge_can_load`/자동 hot-swap 전에 `resolve_run_output_dir`로 `<runs_root>/<run.id>`와 canonical 경로가 정확히 일치하는지 검증합니다(루트 밖·다른 run 디렉터리·symlink 차단).
- 워크스페이스 소스 편집(`edit_apply`, ReAct `write_file`/`apply_patch`)도 `atomic_write_preserve_permissions`로 원자 교체합니다 — 기존 파일 권한은 보존하고, 신규 파일은 Unix 0600으로 생성합니다.
- `edit_apply`도 최종 대상이 심볼릭 링크거나 민감 파일(`.env`, `credentials.json`, 키 파일 등)이면 거부하며, 새 파일 생성은 `create_private_new_file`(`create_new` + Unix 0600) + `sync_all`로 처리합니다.
- `edit_apply`/ReAct `apply_patch`의 대상 파일 읽기는 8MB 상한(`read_text_limited`)을 적용합니다.
- 삭제 명령(`squad_remove`, `lora_forge_remove`, `delete_mistral_model`)은 `resolve_existing_child_dir`/`resolve_existing_dir_under`로 대상이 해당 루트(`~/.lum_squads`, `~/.lum_lora_runs`, 모델 루트) 하위의 일반 디렉터리인지 확인한 뒤에만 `remove_dir_all`을 호출합니다. 루트 밖 경로·루트 자신·심볼릭 링크는 거부하고, squad 브랜치 삭제는 브랜치명 검증을 통과한 경우에만 실행합니다.
- 로컬 git 명령 출력은 `process_io::output_capped`로 제한합니다(git diff/stat 4MB, 컨텍스트·squad git 1MB, MCP `git_diff` 4MB, stderr 64KB). 두 스트림을 별도 스레드로 동시에 읽어 파이프 교착 없이 초과분을 버립니다.
- 보조 프로세스도 상한을 둡니다: SCIP `print` 8MB·인덱스 빌드 1MB 버퍼(120초 타임아웃 kill)·바이너리 `--help` 감지 5초 타임아웃(`status_with_timeout`), LoRA 학습 로그 4KB/줄·Python 런타임 감지 15초 타임아웃, 하드웨어 감지 명령 256KB, `ps` 1MB. `~/.lum_lora_runs.json` 로드도 8MB 상한을 둡니다.
- HuggingFace 모델 다운로드(`mistral_setup`, `models`)는 고유한 숨김 임시 파일(`temp_sibling_path`)을 `create_new` + Unix `0600`(`create_private_new_file`)으로 생성해 기존 파일/심볼릭 링크를 따르지 않고, 스트리밍 → `Content-Length` 일치 검증(`http_client::verify_download_complete`) → `fsync` → `rename`으로 교체합니다. 실패/취소 시 임시 파일·미완성 모델 디렉터리·취소 맵을 정리해 부분·손상 파일이 캐시된 모델로 로드되지 않습니다.
- 셸 통합용 bash/zsh init 파일은 공용 `/tmp` 고정 경로 대신 사용자 홈의 `~/.lum_shell_init/`(Unix 0700) 아래에 원자 0600 파일로 생성합니다 — 다른 로컬 사용자의 파일 선점·교체를 방지합니다.
- Unix에서는 임시/최종 파일 권한을 `0600`으로 설정.
- Healing dataset append/export/rewrite(망각)와 ReAct 백업도 Unix에서 `0600` 파일·`0700` 디렉터리로 제한합니다. append는 `writeln!` 후 `sync_all`, export·rewrite와 백업 manifest는 `atomic_write`를 사용합니다. export의 사용자 지정 `output_path`는 홈 디렉터리 하위의 비민감·비심링크 파일로 제한합니다.
- Squad(`~/.lum_squads.json`)·workspace(`~/.lum_workspaces.json`)·script(`~/.lum_scripts.json`)·skills(`~/.lum_skills.json`) 저장소의 read-modify-write는 뮤텍스로 직렬화해 동시 저장/삭제 시 lost update를 방지합니다. skills 임베딩 캐시 쓰기는 최신 캐시에 임베딩만 병합합니다. `~/.lum_squads` 디렉터리는 Unix `0700`(`ensure_private_dir`)으로 생성합니다.
- 음성 녹음 데이터도 Unix에서 `~/.lum_whisper`·`recordings` 디렉터리를 `0700`, 녹음 WAV와 기본 훅 템플릿 파일을 `0600`으로 생성합니다.
- Whisper 모델 저장 폴더(`~/.lum_whisper/models`)도 Unix `0700`으로 제한하고, `.part-*` 임시 모델 파일은 생성 시점부터 `0600`으로 만들어 flush·`fsync` 후 rename합니다. 실패·rename 실패 시 임시 파일을 삭제합니다.
- 설정 파일 손상 시 `.bak` 백업으로 복구합니다.
- 영속 저장소 로드도 `read_text_limited`로 상한을 둡니다: config·MCP·SSH·scripts 4MB, session·workspace·skills·LoRA runs 8MB, history 32MB, memory·healing dataset 64MB, squad·ReAct backup manifest·`package.json` 1MB. 비대화 파일이 앱 메모리를 소진하거나 손상 백업을 무한 복제하지 않게 합니다.

### 2.7 ReAct 변경 백업·되돌리기

- 각 ReAct run은 `~/.lum_react_backup/`에 쓰기 직전 원본을 백업합니다.
- `manifest.json`으로 앱 재시작 후에도 최근 run을 복원(`react_agent_undo`).
- manifest 복원은 `cwd`를 canonicalize한 뒤 각 entry를 `safe_relative_target_within`으로 먼저 검증하고(디렉터리 생성·삭제·복사 전), 백업 원본 경로에도 같은 검증을 적용해 `../`/절대경로/심볼릭 링크로 작업공간 밖에 디렉터리·파일을 만들지 못하게 합니다.
- `write_file`의 신규 파일(`overwrite=false`)은 `create_private_new_file_sync`(`create_new` + Unix 0600)로 생성한 뒤 `write_all`·`sync_all`하고, 성공 후 백업 manifest에 `Created`를 기록합니다(실패 시 생성 파일 삭제). `overwrite=true`는 백업 후 `atomic_write_preserve_permissions`로 교체합니다.
- 변경 파일은 `Low/Medium/High` 위험도로 분류되어 사후 일괄 표시됩니다.
- 고위험: 빌드/설정 매니페스트, `.env*`, `scripts/`, CI 디렉터리. 저위험: 테스트 파일. 그 외 Medium.

### 2.8 CSP·렌더링 경계

- `src-tauri/tauri.conf.json`에 프로덕션 CSP와 dev CSP를 분리했습니다.
- 프로덕션 CSP는 스크립트/스타일을 `'self'`로 제한하고 외부 CDN origin을 허용하지 않습니다. `script-src`는 `'self'`만 허용(`'wasm-unsafe-eval'` 제거), `frame-src`는 `'none'`으로 iframe을 전면 차단합니다. dev CSP는 Vite HMR용 loopback 연결·인라인/ eval만 추가로 허용합니다.
- 미사용·고장난 동적 UI 샌드박스 컴포넌트(`DynamicUIRenderer`)와 `@babel/standalone` 의존을 제거해 원격 스크립트 실행 경로를 없앴습니다.
- AI 채팅·문서 Markdown은 원시 HTML을 실행하지 않으며(`react-markdown` 기본), 링크는 `classifyMarkdownHref`로 `http(s)`/`mailto`만 허용합니다. `javascript:`/`data:`/`file:`/제어문자 포함 href는 클릭 불가 텍스트로 렌더링합니다 (`src/utils/markdownLinks.ts`).
- 외부 `http(s)`/`mailto` Markdown 링크 클릭은 기본 웹뷰 이동을 막고(`preventDefault`) 스코프 제한된 `openUrl`로 시스템 브라우저/메일 핸들러에 위임합니다.
- Tauri `on_navigation` 가드(`navigation_guard`)가 앱 origin(`tauri://localhost`, `http(s)://tauri.localhost`) 외 페이지 이동을 차단합니다. 디버그 빌드에서만 Vite dev 서버(`http://127.0.0.1:1420`, `http://localhost:1420`)를 허용하며, 위험 스킴(`file:`, `javascript:`, `data:` 등)과 위장 호스트는 항상 거부합니다.
- `src/securityConfig.test.ts`가 CSP의 IPC 허용과 외부 스크립트/스타일 origin 금지를 회귀 검증합니다.

### 2.9 업데이터

- 인앱 자동 설치(updater)는 서명 키가 없는 상태에서 위험하므로 **제거**했습니다.
- `check_for_update`는 최신 버전만 확인하고, 사용자는 GitHub Releases에서 직접 내려받습니다.
- 릴리스 워크플로는 모든 설치 파일의 `SHA256SUMS.txt`를 자동 생성해 같은 릴리스에 업로드합니다. 사용자는 다운로드 후 체크섬을 검증할 수 있습니다.
- 릴리스 태그(`vX.Y.Z`)와 `package.json`/`tauri.conf.json`/`Cargo.toml` 버전이 일치하지 않으면 릴리스 빌드가 실패합니다 (`scripts/check-version.mjs`).
- 태그 릴리스는 `quality` 잡에서 CI와 동일한 게이트(npm audit, 버전 검사, lint, MVP readiness, Vitest, build/번들 크기, fmt, clippy, `cargo test --no-default-features`, `cargo-audit`, Playwright E2E)를 통과한 뒤에만 플랫폼 빌드를 시작합니다 (`needs: quality`).
- `.github/workflows/security-audit.yml`이 매주 월요일 03:00 UTC에 `npm audit --omit=dev --audit-level=high`와 `npm run audit:rust`를 실행해 새 advisory를 정기 점검합니다.
- 모든 GitHub Actions(`checkout`, `setup-node`, `rust-toolchain`, `rust-cache`, `install-action`, `tauri-action`)은 이동 태그 대신 **커밋 SHA**로 고정해 태그 탈취/이동 공급망 공격을 방지합니다(업데이트는 SHA를 의도적으로 갱신).
- `npm run check:workflows`가 CI·릴리스 품질 게이트에서 모든 워크플로 `uses:`가 40자 커밋 SHA인지 검사하고, `dtolnay/rust-toolchain`은 `toolchain:` 입력을 명시하도록 강제해 SHA 고정 회귀를 막습니다.
- 릴리스 바이너리는 가능한 한 코드 서명/공증을 적용하는 것을 권장합니다(플랫폼별 후속 작업).

### 2.10 로컬 데이터 위치

LUM은 다음 위치에만 데이터를 저장합니다(모두 사용자 홈 디렉터리).

| 경로 | 내용 |
|------|------|
| `~/.lum_config.json` | 설정 (API 키 포함 가능) |
| `~/.lum_session.json` | 탭/팬 세션 |
| `~/.lum_memory.json` | 영구 메모리 |
| `~/.lum_healing_dataset.jsonl` | 자동치유 승인/거부 기록 |
| `~/.lum_lora_runs.json`, `~/.lum_lora_runs/` | LoRA 학습 실행 기록 |
| `~/.lum_mcp.json` | MCP 서버 정의 |
| `~/.lum_squads.json`, `~/.lum_squads/` | Worktree squad |
| `~/.lum_react_backup/` | ReAct 변경 백업 |
| `~/.lum_mistral_models/` | 로컬 GGUF/LoRA 모델 |

네트워크로 전송되는 데이터는 사용자가 선택한 백엔드(로컬/LAN/클라우드)에만 한정됩니다.

### 2.11 Tauri capability 최소 권한

- `src-tauri/capabilities/default.json`은 `main` 창에만 적용됩니다.
- `core:default`를 제거하고 프론트가 실제로 사용하는 이벤트 listen/unlisten(`core:event:allow-listen`, `core:event:allow-unlisten`) + 창 제어 명령 6개(`start-dragging`, `start-resize-dragging`, `minimize`, `toggle-maximize`, `close`, `is-maximized`)만 허용합니다. 이벤트 `emit`/`emit-to`와 `path`/`webview`/`menu`/`tray`/`image`/`app` 등 미사용 core 권한, `set-focus` 권한은 없습니다. (기존에 누락됐던 `allow-start-resize-dragging`을 추가해 창 가장자리 리사이즈 기능을 복구)
- `opener:default`를 제거하고 `opener:allow-open-url`을 `http://*`, `https://*`, `mailto:*`로 명시 제한했습니다 (`tel:` 및 `open-path` 권한 없음).
- 프론트엔드가 사용하지 않는 `dialog:allow-open`·`global-shortcut:default` 권한도 제거했습니다. 파일/폴더 선택과 전역 단축키는 각각 Rust 커맨드와 Rust 플러그인 핸들러에서 직접 호출합니다.
- 로컬 경로 동작은 OS 기본 앱 실행(`openPath`) 대신 `revealItemInDir`(파일 탐색기에서 선택)만 사용합니다. 작업 공간 파일, 음성 훅/transcript, LoRA 결과 폴더 모두 동일합니다.
  - 참고: `reveal-item-in-dir`은 플러그인 명령 구조상 경로 스코프가 없어 임의 경로를 탐색기에서 선택할 수는 있으나, 파일을 실행하지는 않습니다.
- `opener`/`shell`/`fs` 등 위험 플러그인 권한의 부재와 URL 스코프는 `securityConfig.test.ts`가 회귀 검증합니다.

---

## 3. 운영 가이드

1. **클라우드 동의는 필요할 때만 켜세요.** `cloud_consent`가 꺼져 있으면 Gemini 호출이 거부됩니다.
2. **AI 서버는 loopback/LAN을 우선**하고, 원격 URL은 신뢰하는 호스트만 입력하세요.
3. **MCP는 `mcp:server/tool` 단위로 승인**하고, 사용하지 않는 서버는 비활성화하세요.
4. **ReAct 실행 후 변경 파일과 위험도를 확인**하고, 필요하면 "변경 되돌리기"를 사용하세요.
5. **모델 파일은 신뢰할 수 있는 출처에서만** 받으세요. GGUF/LoRA 로더는 서드파티 코드입니다.
6. **API 키가 포함된 `~/.lum_config.json`의 파일 권한**을 확인하세요. Unix에서는 `chmod 600`을 권장합니다.
7. **데스크톱 제어 도구는 기본 비활성**입니다. 필요한 경우에만 켜고, 화면에 민감 정보가 없는 상태에서 사용하세요.
8. **업데이트는 GitHub Releases에서 수동 다운로드**하고, 함께 제공되는 `SHA256SUMS.txt`로 체크섬을 검증하세요.

---

## 4. 취약점 신고

- 공개 이슈 대신 **GitHub Security Advisories**(비공개)로 신고해 주세요.
- 포함할 정보: LUM 버전/커밋, OS, 재현 절차, 영향 범위, 가능하면 PoC.
- 확인까지 영업일 기준 7일, 수정 일정은 심각도에 따라 협의합니다.
- 공개는 수정 릴리스 이후 협의된 시점에 진행합니다.

---

## 5. 알려진 한계 (Known Limitations)

| 항목 | 설명 | 후속 방향 |
|------|------|-----------|
| `shell` 도구 | `Blocked`/`Dangerous` 패턴은 자동 거부하지만 정적 패턴 휴리스틱이며 완전한 샌드박스가 아님(난독화·스크립트 파일 내부 명령은 검사 범위 밖) | 명령별 정책/OS 샌드박스 검토 |
| 프롬프트 인젝션 | 완전 차단 불가 — 경로/도구/전송 게이트로 피해 최소화 | 도구별 세분화·정책 강화 |
| 로컬 경로 노출 | `reveal-item-in-dir`은 경로 스코프가 없어 임의 경로를 탐색기에서 선택 가능(파일 실행 권한 아님) | Tauri 플러그인 스코프 지원 시 제한 |
| GGUF/LoRA 파서 | mistralrs 등 서드파티 로더의 메모리 안전성에 의존 | 업스트림 추적 및 샌드박스 검토 |
| 코드 서명 | 설치 파일이 OS 코드 서명/공증되지 않음(체크섬 `SHA256SUMS.txt`는 제공) | Windows/macOS 서명 자동화 |
| 음성 훅 | `LUM_VOICE_*` 환경변수/스크립트가 로컬에서 실행됨(정적 안전 게이트로 `Blocked`/`Dangerous` 차단, 스크립트는 `~/.lum_whisper` 바로 아래로 제한) | 훅 서명/OS 샌드박스 검토 |
| LAN 검색 | 사설 RFC1918 `/24` 대역에 probe를 보냄(사용자 트리거, 리다이렉트/프록시 차단, 응답 1MB 제한) | 범위/포트 설정 옵션 |

---

## 6. 회귀 가드

보안 불변식은 테스트로 고정되어 있습니다. 변경 시 다음을 반드시 통과해야 합니다.

```bash
cd src-tauri
cargo test --no-default-features
cargo clippy --no-default-features --all-targets -- -D warnings
```

Rust 의존성 감사(기본 빌드 그래프 기준, `cargo-audit` 필요):

```bash
npm run audit:rust
```

- `scripts/check-rust-audit.mjs`가 `cargo tree --no-default-features`에 실제로 포함된 패키지의 advisory만 검사합니다.
- 현재 기본 빌드 그래프에서 허용 중인 advisory는 **0건**이며, 새 advisory가 추가되면 CI가 실패합니다. `src-tauri/audit-baseline.json`은 불가피한 예외를 사유와 함께 기록하는 기준선입니다.
- `embedded-ai`/`local-ai` 같은 optional 기능을 활성화한 빌드는 별도로 `cargo audit --file src-tauri/Cargo.lock`을 확인하세요 (optional 기능 전용 의존성은 기본 그래프 감사 범위 밖).
  - 2026-12-30 기준 전체 lockfile advisory 34건은 모두 optional 기능 전용 의존성(`zip` 20, `quick-xml` 6, `zbus` 2, `gix-features` 1, `html2text` 1, `libsqlite3-sys` 1, `zstd-safe` 1, `zstd-sys` 1, `zvariant` 1)이며, `mistralrs` 고정 rev 및 상위 크레이트의 major 제약으로 잔존합니다. 기본 빌드 그래프는 0건입니다.

주요 가드:
- `validate_safe_path_*` — cwd 외부/traversal/금지 prefix/심볼릭 링크/민감 파일 쓰기·삭제 차단
- `path_guard::tests` — 안전한 자식 디렉터리 준비/존재 디렉터리 경계 검증/상대 경로 검증, symlink 탈출 거부(Unix), Windows 예약어/제어문자/후행 점·공백 거부, 민감 경로 컴포넌트 판정
- `commands::context::tests` — `read_path_for_context` 민감 파일 제외 및 프로젝트 밖 symlink 차단, `read_text_file` 민감 파일/symlink 거부
- `commands::scip::tests` — `.lum_scip` 파일/symlink(Unix) 시 인덱스 미탐지·외부 미생성
- `healing_dataset::tests` — export 경로 홈 하위·비민감·비탈출 검증
- `validate_ai_base_url_*` — 스킴/메타데이터 차단(IPv6 zone/scope·mapped·후행 점·10/16진 IPv4 변형 포함)
- `http_client::tests` — AI 클라이언트 302 리다이렉트 미추적 + 공용 HTTPS 리다이렉트 정책(HTTP/메타데이터 차단) + 스트리밍 응답 1MB 상한(`Content-Length` 누락/거짓에도 강제) + AI 스트림 누적 상한(`account_stream_bytes`) + 다운로드 길이 불일치 검증
- `models::tests` — HF 파일 경로 traversal 거부 + HF HTTP 코드 분류
- `process_io::tests` — 상한 출력 수집(동기·비동기 양쪽 파이프 동시 drain, 초과분 폐기, 비동기 타임아웃 kill, 동기 `status_with_timeout` 타임아웃 kill) 및 `mcp::tests` `read_line_capped` 경계/초과 거부
- `lora_forge::tests` — `next_line_bounded` 긴 줄 절단/잘림 표시 경계, run output_dir 경계 검증
- `mcp_server::tests` — `format_directory_entries` 항목 수/바이트 상한
- `mcp::tests` — `read_line_capped` 경계, `command_exists` 타임아웃/미존재 판정
- `audio::tests` — 보이스 훅 안전 게이트/경로 경계 + Whisper 다운로드 리다이렉트/크기 상한 + 전사 파일 1MB 상한
- `redact_secrets_*` — API 키/PEM/Bearer/Basic/JWT 마스킹(확장 토큰 접두사 포함) 및 일반 코드 보존
- `is_mcp_call_allowed_*` — `mcp:server/tool` 화이트리스트
- `save_config_*` — 원자 저장/백업 복구, `load_config` 상한 초과 파일 기본값 폴백
- `fs_atomic::tests` — 원자 쓰기 잔여물 없음, Unix 0700/0600 권한, 상한 텍스트 읽기(`read_text_limited`) 크기/UTF-8 검증, 다운로드 임시 파일 고유명/`create_new`/0600 검증
- `react_agent_undo_*` — 백업/복원 정합성, `format_dir_entries` 목록 항목/바이트 상한, manifest 복원 traversal 거부
- `edit_apply::tests` — 민감 파일/기존 symlink/ADS 콜론 파일명 편집 거부
- `sandbox::tests` — 차단/위험/경고/안전 명령 분류 및 우회 패턴(`rm -fr /`, 파이프→셸, fork bomb, `chmod -R 777 /`, 디스크 파괴 도구 등)
- `audio::tests` — 보이스 훅 env 명령 안전 게이트 및 스크립트 경로 경계(외부/하위/심볼릭 링크) + Whisper 다운로드 HTTPS 리다이렉트/크기 상한
- `test_runner::tests` — 악성 `scripts.test` 자동 감지 제외, 위험한 사용자 지정 테스트 명령 거부
- `navigation_guard::tests` — 앱 origin만 허용, 디버그 dev 서버 한정, 외부/위장 호스트/위험 스킴 차단
- `markdownLinks.test.ts` — Markdown href 스킴 허용/차단(javascript:, data:, file:, 제어문자)
- `src/securityConfig.test.ts` — CSP IPC 허용 + 외부 스크립트/스타일 origin 금지 + opener capability(http/https만, `open-path`/`opener:default`/`dialog:`/`global-shortcut:`/`shell:`/`fs:` 금지) + `core:` 최소 권한 목록
