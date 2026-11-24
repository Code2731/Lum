# LUM 오픈소스 기술 조사 — 2025~2026

- 조사 기준일: 2026-10-08 (한국 시간)
- 대상 저장소: `J:\MyProject\Lum` / [Code2731/Lum](https://github.com/Code2731/Lum)
- 로컬 기준 커밋: `0fda00ca88783d609f69a61623141a07025aa1d0`
- 상태: 기술 검토와 PoC 제안. 설치·통합·성능 측정은 수행하지 않았다.
- 범위: 요청한 11개 후보의 공식 저장소, 라이선스, 릴리스, 성능 자료를 확인했다.

## 1. 권고

**Promptfoo로 평가 기준을 먼저 만든다.** 다음으로 Apple Silicon에서는 vllm-mlx를 비교한다. 여러 모델 공급자를 운영할 때 LiteLLM을 검토한다. 호출 원인을 분석해야 할 때 Langfuse를 검토한다. 메모리와 에이전트 프레임워크는 기존 구현의 한계를 측정한 뒤 선택한다.

LUM의 중심은 로컬 추론과 Rust 실행 경계다. 외부 Python 서비스가 필수인 구조로 바꾸면 설치 부담이 증가한다. 클라우드 기본값을 그대로 사용하면 로컬 처리 정책도 달라진다. 따라서 도구는 선택형 개발 도구 또는 외부 서비스로 먼저 평가한다.

| 우선순위 | 의미 | 후보 |
| --- | --- | --- |
| P0 | 가장 먼저 평가한다 | Promptfoo |
| P1 | 조건에 맞으면 다음 PoC를 수행한다 | vllm-mlx(Apple Silicon), LiteLLM(다중 공급자), Langfuse(관측 필요) |
| P2 | 기존 기능의 한계가 확인되면 비교한다 | Mem0, LangGraph, Pydantic AI |
| P3 | 별도 인프라 또는 특정 요구가 있을 때 검토한다 | Graphiti, SGLang, OpenHands, smolagents |

이 순위는 LUM 적합성에 대한 판단이다. 프로젝트의 일반적인 품질 순위가 아니다. P1 후보를 모두 설치할 필요는 없다.

## 2. 검증 범위와 한계

앞선 ChatGPT 대화를 읽었다. 사용자 요청과 후보 목록은 확인했다. 그러나 답변 본문은 `chatgpt-content-reference` 표시만 반환됐다. 따라서 앞선 답변에 나온 수치 전체를 항목별로 대조할 수 없었다. 본 문서는 공식 자료에서 다시 확인한 주장만 기록한다. 앞선 답변의 나머지 수치는 **원문 접근 불가로 미검증**이다.

성능 근거는 다음과 같이 구분한다.

| 표기 | 의미 |
| --- | --- |
| 출처 확인 | 공식 자료에 같은 수치 또는 기능 설명이 있다 |
| 재현 미실시 | 해당 실험을 이번 조사에서 실행하지 않았다 |
| 직접 비교 불가 | 모델·하드웨어·워크로드·제품 범위가 LUM과 다르다 |
| 미확인 | 신뢰할 수 있는 동일 조건의 수치를 확보하지 못했다 |
| 제안 목표 | PoC의 판정 기준이다. 측정 결과가 아니다 |

공식 README와 개발팀 논문은 1차 자료다. 독립 실사용 검증과는 다르다. 별점과 최근 커밋도 성능 및 안정성의 증거가 아니다. 아래 이슈 표는 운영 위험의 표본이다. 오류 발생률을 나타내지 않는다.

GitHub 메타데이터는 REST API로 직접 조회했다. 기본 브랜치의 최신 커밋과 릴리스를 분리했다. `releases/latest`는 모노레포의 부속 패키지를 반환할 수 있다. Mem0, Promptfoo, LangGraph는 릴리스 목록에서 관련 패키지를 다시 확인했다. 활동성의 정량 범위는 최신 커밋·릴리스·별점 스냅샷이다. 최근 90일 커밋 수, 기여자 집중도, 이슈 해결시간은 집계하지 않았다.

Firecrawl은 크레딧 부족으로 실패했다. 공식 웹 페이지, GitHub REST API, 공식 raw 파일로 보완했다. 라이선스는 루트 LICENSE와 예외 경로를 확인했다. 모델 가중치와 추가 의존성의 라이선스는 별도로 확인해야 한다.

## 3. 현재 LUM 구조와 기술 스택

조사 시점의 `docs/`에는 `BETA_READINESS.md`가 있었다. 개발 상태와 로드맵은 루트의 `PROGRESS.md`, `NEXT_PHASES.md`, `NEXT_PHASES_CODE_INTEL.md`에도 나뉘어 있다. 이번 문서는 신규 기술 조사이므로 `docs/OPEN_SOURCE_RESEARCH_2025_2026.md`에 둔다. 기존 상태 문서와 코드는 수정하지 않는다.

| 영역 | 실제 확인 사항 | 통합에 주는 영향 |
| --- | --- | --- |
| 앱 | Tauri v2, Rust 2021, portable-pty, Tokio, reqwest | Rust 코드에 Python SDK를 바로 넣을 수 없다 |
| UI | React `^19.1.0`, TypeScript `~5.8.3`, Vite `^7.0.4`, Tailwind v4, Radix | JS 개발 도구는 연결하기 쉽다. UI SDK는 Rust 추론을 자동으로 추적하지 않는다 |
| 추론 | `embedded-ai` 선택 기능. mistralrs/mistralrs-core의 Git `master` 의존성. Windows/Linux CUDA, macOS Metal | AGENTS.md의 “0.8.1”만으로 설치 버전을 확정하면 안 된다. PoC에는 실제 빌드 커밋을 기록한다 |
| 외부 모델 | Ollama, OpenAI 호환 xLLM, Gemini 라우팅 | vllm-mlx·SGLang·LiteLLM의 HTTP 경로를 평가할 수 있다 |
| HTTP 경로 | `ai.rs`에서 `/v1/models`, `/v1/chat/completions` 사용 | 설정의 base URL에 `/v1`을 넣으면 중복될 수 있다 |
| 인증 | 단건·스트리밍 요청은 `xllm_api_key`를 `x-api-key`로 전달한다. `get_server_model_id` 요청에는 인증 헤더가 없다 | Bearer 인증과 보호된 모델 목록을 쓰는 서버는 무변경 연결을 보장할 수 없다 |
| 요청 바디 | 선택 설정에 따라 `draft_model`, `speculative_ngram` 등 확장 필드가 들어간다 | 공급자마다 허용 필드가 다르다. 400 응답과 무시 동작을 검사한다 |
| 메모리 | `recall.rs`가 history/healing/memory를 통합 검색한다. 시간 필터와 삭제 명령이 있다 | Mem0·Graphiti와 중복된다. 먼저 기존 검색의 품질과 비용을 측정한다 |
| 메모리 확장 | `recall_backend.rs`에 `RecallVectorBackend`가 있다. 현재 실제 구현은 local-cosine이다. zvec 키도 local-cosine으로 폴백한다 | 이 인터페이스는 벡터 유사도 계산용이다. Mem0의 저장·갱신 API를 바로 교체하는 인터페이스는 아니다 |
| 에이전트 | 자체 ReAct, 기본 `MAX_STEPS = 25`, 파일 변경, 테스트, MCP 도구 호출, 경로 검증, 백업·되돌리기 | 새 프레임워크 도입 시 현재 실행 경계를 보존해야 한다 |
| 관측 | AI 경로 이벤트와 Privacy Ledger, observed 호출 경로 | Langfuse는 단순 배지 대체보다 작업→추론→도구의 연결에 가치가 있다 |
| 평가 | Vitest, Playwright, Rust 테스트 | Promptfoo는 모델 응답 평가를 보완한다. 기존 코드 테스트를 대체하지 않는다 |

근거: [package.json](../package.json), [Cargo.toml](../src-tauri/Cargo.toml), [프로젝트 지침](../AGENTS.md), [AI 라우팅](../src-tauri/src/commands/ai.rs), [Recall](../src-tauri/src/commands/recall.rs), [Recall 백엔드](../src-tauri/src/commands/recall_backend.rs), [ReAct](../src-tauri/src/commands/react_agent.rs), [베타 상태](BETA_READINESS.md).

`@sglang`은 xLLM의 별칭이다. SGLang 엔진이 설치됐다는 뜻이 아니다. 후보 이름 검색에서 다른 10개 후보의 직접 연결은 확인되지 않았다. 이 결과는 조사한 소스와 매니페스트 범위에 한정한다.

## 4. GitHub·라이선스·활동성 비교

모든 후보는 조회 시점에 archived=false였다. 날짜는 한국 시간으로 변환했다. 날짜 단위 스냅샷이므로 같은 날의 추가 커밋은 반영되지 않을 수 있다.

| 후보 / GitHub | 라이선스 범위 | 최근 기본 브랜치 커밋(KST) | 관련 릴리스(KST) | 별점 | 활동성 판정 |
| --- | --- | --- | --- | ---: | --- |
| [LiteLLM](https://github.com/BerriAI/litellm) | MIT. `enterprise/` 별도 | 10-08 | [v1.104.2](https://github.com/BerriAI/litellm/releases/tag/v1.104.2), 10-08 | 60,351 | 최근 코드·테스트 갱신. 공급자 변화 대응 부담 |
| [Langfuse](https://github.com/langfuse/langfuse) | MIT Expat. `ee/`, `web/src/ee/`, `worker/src/ee/` 별도 | 10-08 | [v4.54.0](https://github.com/langfuse/langfuse/releases/tag/v4.54.0), 10-07 | 35,515 | 최근 ingestion 기능 갱신. v4 계약 확인 필요 |
| [Mem0](https://github.com/mem0ai/mem0) | Apache-2.0 | 10-07 | [Python v2.2.1](https://github.com/mem0ai/mem0/releases/tag/v2.2.1), [TS v3.3.1](https://github.com/mem0ai/mem0/releases/tag/ts-v3.3.1), 09-26 | 66,809 | SDK·문서 갱신. Python/TS 버전 별도 관리 |
| [vllm-mlx](https://github.com/waybarrios/vllm-mlx) | Apache-2.0 | 10-03 | [v0.5.0](https://github.com/waybarrios/vllm-mlx/releases/tag/v0.5.0), 09-18 | 1,613 | 최근 정리 커밋. 상대적으로 작은 생태계 |
| [Promptfoo](https://github.com/promptfoo/promptfoo) | MIT | 10-08 | [CLI 0.124.0](https://github.com/promptfoo/promptfoo/releases/tag/0.124.0), 10-06 | 25,811 | 최근 CLI·의존성 갱신. code-scan-action 버전과 구분 |
| [LangGraph](https://github.com/langchain-ai/langgraph) | MIT 라이브러리. 배포 플랫폼 조건 별도 | 10-08 | [Python 1.2.14](https://github.com/langchain-ai/langgraph/releases/tag/1.2.14), 10-06 | 42,884 | 상태 저장 관련 수정 확인. CLI/SDK/JS 버전과 구분 |
| [Graphiti](https://github.com/getzep/graphiti) | Apache-2.0. 그래프 DB 조건 별도 | 10-08 | [v0.30.2](https://github.com/getzep/graphiti/releases/tag/v0.30.2), 09-09 | 31,549 | 최근 보안 의존성 갱신. 그래프 운영 필요 |
| [Pydantic AI](https://github.com/pydantic/pydantic-ai) | MIT. Logfire·Gateway 서비스 조건 별도 | 10-08 | [v2.54.0](https://github.com/pydantic/pydantic-ai/releases/tag/v2.54.0), 10-03 | 20,487 | 최근 관측 UI 관련 수정. 공급자 API 호환성 확인 |
| [SGLang](https://github.com/sgl-project/sglang) | Apache-2.0 | 10-08 | [v0.5.21](https://github.com/sgl-project/sglang/releases/tag/v0.5.21), 10-02 | 36,864 | 최근 추론 기능 갱신. GPU·커널 조합 검증 필요 |
| [OpenHands](https://github.com/OpenHands/OpenHands) | 조사 시점 루트 MIT. 다른 저장소·서비스 조건 별도 | 10-08 | [v1.25.0](https://github.com/OpenHands/OpenHands/releases/tag/v1.25.0), 10-06 | 90,261 | 최근 Agent Canvas 갱신. 과거 에이전트 구조와 구분 |
| [smolagents](https://github.com/huggingface/smolagents) | Apache-2.0 | 10-06 | [v1.26.0](https://github.com/huggingface/smolagents/releases/tag/v1.26.0), 05-29 | 29,732 | 최근 문서 CI 갱신. 릴리스 간격은 다른 후보보다 길다 |

GitHub 자동 라이선스 분류는 LiteLLM·Langfuse에 NOASSERTION을 반환했다. 루트 LICENSE를 직접 읽어 MIT 영역과 별도 영역을 구분했다. 두 저장소 전체를 단일 MIT라고 표기하지 않는다.

라이선스 원문: [LiteLLM](https://github.com/BerriAI/litellm/blob/main/LICENSE), [Langfuse](https://github.com/langfuse/langfuse/blob/main/LICENSE), [Mem0](https://github.com/mem0ai/mem0/blob/main/LICENSE), [vllm-mlx](https://github.com/waybarrios/vllm-mlx/blob/main/LICENSE), [Promptfoo](https://github.com/promptfoo/promptfoo/blob/main/LICENSE), [LangGraph](https://github.com/langchain-ai/langgraph/blob/main/LICENSE), [Graphiti](https://github.com/getzep/graphiti/blob/main/LICENSE), [Pydantic AI](https://github.com/pydantic/pydantic-ai/blob/main/LICENSE), [SGLang](https://github.com/sgl-project/sglang/blob/main/LICENSE), [OpenHands](https://github.com/OpenHands/OpenHands/blob/main/LICENSE), [smolagents](https://github.com/huggingface/smolagents/blob/main/LICENSE).

## 5. 성능 주장 재검증

| 후보 / 주장 | 확인한 근거와 조건 | 판정 / LUM 적용 한계 |
| --- | --- | --- |
| LiteLLM: p95 8ms, 약 1k RPS | [공식 벤치마크](https://docs.litellm.ai/docs/benchmarks). fake OpenAI endpoint를 사용한다. 표의 overhead와 전체 HTTP 지연은 다른 지표다 | 출처 확인, 재현 미실시. 모델 생성 지연을 포함한 LUM 응답시간으로 해석하면 안 된다 |
| Mem0: 품질 +26%, p95 -91%, 토큰 비용 >90% 절감 | [2025 논문](https://arxiv.org/abs/2504.19413). LoCoMo, LLM-as-a-Judge. +26%는 OpenAI 대비 상대 개선이다. 지연·비용은 full-context 대비다 | 출처 확인, 재현 미실시. +26%p가 아니다. 기존 LUM Recall 대비 결과가 아니다 |
| Mem0: LoCoMo 92.5, LongMemEval 94.4 | [현재 README](https://github.com/mem0ai/mem0#readme)는 관리형 플랫폼 결과이며 독점 최적화를 포함한다고 명시한다 | 출처 확인. OSS SDK의 보장 점수로 사용할 수 없다. 2025 논문 결과와 혼합하지 않는다 |
| vllm-mlx: Qwen3-30B-A3B 127.7 tok/s | [README](https://github.com/waybarrios/vllm-mlx#performance): M4 Max 128GB, 4-bit, greedy, single stream | 출처 확인, 재현 미실시. 동일 문서군의 [LLM 표](https://github.com/waybarrios/vllm-mlx/blob/main/docs/benchmarks/llm.md)는 123.9 tok/s와 TTFT 126.9ms를 제시한다. 두 결과를 하나의 확정 수치로 합치지 않는다 |
| vllm-mlx: 배칭으로 1.5~3배 | 위 LLM 표의 5개 동시 요청 비교. 모델별 1.51~3.39배, 30B-A3B는 2.38배 | 출처 확인. 합산 처리량 증가다. 개별 요청 응답시간 개선을 뜻하지 않는다. 단일 스트림 LUM에 같은 배율을 적용할 수 없다 |
| Graphiti/Zep: DMR 94.8% vs 93.4%, 지연 -90% | [2025 Zep 논문](https://arxiv.org/abs/2501.13956). DMR·LongMemEval의 Zep 실험 | 출처 확인. 상용 Zep과 현재 OSS Graphiti는 제품 범위가 다르다. [README](https://github.com/getzep/graphiti#zep-vs-graphiti)는 sub-200ms를 Zep에 표시하고 Graphiti 성능은 구성 의존으로 구분한다 |
| SGLang: 최대 6.4배 처리량 | [SGLang 논문](https://arxiv.org/abs/2312.07104). 2023 제출, 2024 수정. 여러 LLM 프로그램 워크로드 비교 | 출처 확인. 2025~2026 신규 실험이 아니다. 현재 v0.5.21 또는 LUM의 mistralrs 대비 배율로 사용할 수 없다 |
| smolagents: 30% 적은 단계 | [README](https://github.com/huggingface/smolagents#readme)가 [2024 CodeAct 논문](https://arxiv.org/abs/2402.01030)을 인용한다 | 주장과 인용 출처 확인. CodeAct 연구를 현재 smolagents 전체의 30% 시간 단축으로 해석하면 안 된다 |
| Langfuse | 추적과 평가 기능은 확인했다. LUM 호출의 계측 오버헤드 수치는 확보하지 못했다 | 미확인. UI 조회 성능과 추론 속도를 구분한다 |
| Promptfoo | 평가 CLI와 custom provider 기능은 확인했다. LUM의 품질 향상률은 측정하지 않았다 | 미확인. 도구 자체가 응답 품질을 자동으로 올리지는 않는다 |
| LangGraph | checkpoint·복구·human-in-the-loop 기능은 확인했다. LUM 대비 성공률·시간 비교는 없다 | 미확인. 기능 지원과 성능 향상을 구분한다 |
| Pydantic AI | typed output·도구·평가 기능은 확인했다. LUM 대비 오류 감소율은 없다 | 미확인. 구조화 출력은 로컬 모델의 지원과 품질에 의존한다 |
| OpenHands | 현재 저장소는 Agent Canvas를 안내한다. 고정 모델·버전·예산을 갖춘 LUM 대비 코딩 점수는 확보하지 못했다 | 미확인. 과거 SWE-bench 수치를 현재 Canvas 또는 임의의 로컬 모델에 전용하지 않는다 |

여기서 “출처 확인”은 실험의 재현 성공을 뜻하지 않는다. 미검증 수치는 도입 효과 산정에 사용하지 않는다.

## 6. 후보별 통합 평가

난이도는 낮음/중간/높음으로 표시한다. 낮음은 외부 개발 도구 연결이다. 중간은 서비스 운영과 제한된 어댑터가 필요하다. 높음은 저장·실행 경계 또는 런타임 수명주기를 새로 설계해야 한다. PoC 기간은 1인 작업의 계획 범위다. 완료 보장이 아니다.

### 6.1 Promptfoo — P0 / 낮음(HTTP), 중간(앱 전체)

모델·프롬프트·RAG 응답의 회귀 평가에 적합하다. 기존 Node 개발 환경을 활용할 수 있다. [custom provider](https://www.promptfoo.dev/docs/providers/custom-api/)로 결과를 평가할 수 있다. 외부 xLLM endpoint 평가와 앱 전체 평가를 구분한다. endpoint만 테스트하면 Rust 라우팅·MCP·백업은 검증되지 않는다.

먼저 명령 생성·설명·수정 제안 100개를 평가한다. 앱 전체 평가는 기록된 실행 결과 또는 별도 테스트 어댑터로 확장한다. 임베디드 mistralrs에는 공개 HTTP 서버가 없으므로 직접 연결을 가정하지 않는다. 로컬 채점과 결과 보관을 먼저 사용한다. 클라우드 LLM 판정기를 쓰면 추가 비용과 데이터 전송이 생긴다.

- PoC: 2~3일. Windows/macOS/Linux 사례를 분리한다.
- 지표: 명령 성공률, 위험 명령 제안률, 응답 형식 준수율, 한국어 의미 보존, p95, 토큰 비용.
- 통과 기준: 동일 fixture 100건을 3회 평가할 수 있다. 위험 사례 누락은 0건이다. 형식 준수율은 95% 이상이다. 모델·프롬프트 버전별 결과를 비교할 수 있다.

### 6.2 LiteLLM — P1(다중 공급자) / 중간

여러 공급자의 호출·비용·재시도 정책을 통합할 때 유용하다. LUM에는 Rust SDK 대신 외부 Proxy를 연결하는 방식이 자연스럽다. 임베디드 호출은 Proxy를 통과하지 않는다. 로컬 기본 경로에 Proxy를 강제하면 별도 프로세스 운영이 필요하다. 근거: [저장소](https://github.com/BerriAI/litellm), [Proxy 문서](https://docs.litellm.ai/docs/proxy/quick_start).

`/v1` base URL, 모델 목록, SSE, 취소, 오류, 인증을 먼저 확인한다. 현재 `x-api-key` 방식은 Proxy의 Bearer 인증과 별도 검증이 필요하다. 무인증 loopback 연결로 제한된 PoC는 가능하지만 제품 통합의 해결책은 아니다. 인증 헤더 어댑터가 필요하면 후속 코드 작업으로 분리한다. 이번 조사에서 설정을 바꾸지 않는다.

- PoC: 3~5일. 로컬 모델 1개와 허용된 클라우드 공급자 1개를 비교한다.
- 지표: 직접 호출 대비 추가 p95, 재시도 수, 실패율, 비용 집계 오차, 실제 호출 경로.
- 통과 기준: 추가 p95 ≤50ms 및 ≤기준선 5%. 재시도 상한 준수 100%. 공급자 변경 후 계약 테스트 전부 통과. 로컬 전용 요청의 클라우드 전송 0건.

### 6.3 Langfuse — P1(관측 필요) / 중간(계측), 높음(자가 호스팅)

작업→모델→도구의 추적을 연결하면 실패 원인을 찾기 쉽다. [OpenTelemetry HTTP 수집](https://langfuse.com/integrations/native/opentelemetry)을 통해 Rust 계측을 연결할 수 있다. React SDK만 추가하면 임베디드 추론과 Rust 도구의 상세 추적은 빠진다. v4 ingestion header와 span 속성 전파를 확인한다.

[공식 Compose](https://github.com/langfuse/langfuse/blob/main/docker-compose.yml)는 web/worker와 PostgreSQL·ClickHouse·Redis·MinIO를 포함한다. 데스크톱 앱의 기본 의존성으로는 운영 부담이 크다. 개발용 선택 서비스로 먼저 평가한다. 기본 이벤트는 모델 ID, 경로, 지연, 토큰, 결과 코드로 제한한다. 명령·소스 원문 수집은 별도 설정으로 검토한다.

- PoC: 4~7일. 라우팅 100건과 ReAct 20건을 추적한다.
- 지표: trace 연결률, 이벤트 유실률, 앱 추가 p95, 저장량, CPU/RSS, 삭제 반영 시간.
- 통과 기준: 연결률 ≥99%, 추가 p95 ≤50ms 및 ≤5%, 마스킹 fixture에서 비밀 노출 0건. 관측 서버 종료 시 앱 요청은 계속 완료된다.

### 6.4 vllm-mlx — P1(Apple Silicon) / 중간

Apple Silicon 외부 추론 서버 후보다. OpenAI 호환 서버와 continuous batching이 확인된다. vLLM과 유사한 설계를 사용하는 별도 MLX 프로젝트다. CUDA vLLM의 기능·성능을 자동으로 상속한다고 보지 않는다. Windows의 대체 추론 엔진으로도 취급하지 않는다. 근거: [저장소](https://github.com/waybarrios/vllm-mlx), [클라이언트 검증 범위](https://github.com/waybarrios/vllm-mlx/blob/main/docs/guides/client-acceptance.md).

현재 `mlx_lm.server`와 같은 모델·양자화로 먼저 비교한다. mistralrs 비교에는 모델 파일 형식과 커널 차이를 기록한다. 동일 모델을 실행할 수 없는 경우 제품 전체 비교로 표시한다. 외부 서버 설치·모델 로드·종료·재연결을 포함한다. 공개 성능 표에는 README와 상세 표의 값 차이가 있다. PoC에서는 선택 커밋의 benchmark script와 입력을 고정한다.

- PoC: 3~5일. Apple Silicon 실기기 확보가 전제다.
- 지표: TTFT p50/p95, decode tok/s, 전체 완료시간, 동시 1/4/8 합산 처리량, 메모리, 취소 회수시간.
- 통과 기준: 동시 4 요청 처리량 ≥기준선 1.3배. 단일 요청 p95 악화 ≤10%. 요청 100건에서 파싱 실패 0건. 취소 후 자원 회수 ≤2초. 차이가 작으면 기존 서버를 유지한다.

### 6.5 Mem0 — P2 / 중간~높음

대화에서 기억을 추출하고 갱신해야 할 때 검토한다. 기존 Recall은 검색·삭제 기능을 이미 제공한다. 먼저 “오래된 선호 갱신”, “중복 기억”, “세션 간 개인화”의 실패율을 측정한다. 단순 벡터 검색 속도 문제가 있으면 Mem0 전체보다 현재 저장소 최적화가 작을 수 있다. 근거: [OSS 저장소](https://github.com/mem0ai/mem0).

Python 서비스 또는 별도 Node 계층을 선택한다. Rust의 유사도 trait만 교체해서 붙일 수는 없다. 추가 저장소와 임베딩·추출 모델도 필요하다. 로컬 제공자와 저장소를 명시한다. 기존 memory/history/healing ID, 프로젝트 범위, 삭제·export 계약을 어댑터에서 보존한다. 관리형 플랫폼의 점수는 OSS 목표값으로 사용하지 않는다.

- PoC: 5~8일. 기존 Recall과 Mem0 OSS를 같은 200개 질문으로 비교한다.
- 지표: Recall@5, 사실 정확도, 오래된 기억 오사용률, 중복률, 검색 p95, 추출 토큰·시간, 전체 저장량.
- 통과 기준: 사실 정확도 +5%p 또는 중복률 30% 상대 감소. 검색 p95 악화 ≤10%. 삭제 후 검색 재노출 0건. 로컬 전용 실험에서 외부 전송 0건.

### 6.6 LangGraph — P2 / 높음

장기 작업의 checkpoint·재개·승인 대기에 적합하다. 자체 ReAct가 중단 후 상태를 복구하지 못하는 사례를 먼저 확보한다. 단순 도구 루프를 옮기기 위한 목적이라면 비용 대비 이익이 작다. Python뿐 아니라 [LangGraph.js](https://github.com/langchain-ai/langgraphjs)도 검토할 수 있다. Python 저장소의 라이선스·버전 표는 JS 패키지의 검증을 대신하지 않는다.

프레임워크는 외부 오케스트레이터로 먼저 사용한다. 도구 실행은 LUM MCP 또는 명시적 Rust 어댑터로 연결한다. 작업 ID·승인 상태·취소·백업을 한 계약으로 묶는다. checkpoint 복구 시 쓰기 도구가 재실행되지 않도록 멱등성을 검증한다. durable execution이 파일 변경의 exactly-once를 자동 보장하지는 않는다. 근거: [저장소](https://github.com/langchain-ai/langgraph).

- PoC: 5~10일. 읽기→수정→테스트 작업 20개에 강제 중단을 삽입한다.
- 지표: 복구 성공률, 중복 도구 실행, 승인 경계 우회, checkpoint 비용, 작업 성공률.
- 통과 기준: 중단 복구 ≥95%, 중복 쓰기 0건, 승인 우회 0건. 기존 ReAct 대비 성공률이 개선되지 않으면 보류한다.

### 6.7 Graphiti — P3 / 높음

시간에 따라 바뀌는 관계와 근거를 검색해야 할 때 유용하다. 코드 RAG나 명령 이력 검색만으로는 그래프 DB 도입 이유가 약하다. [README](https://github.com/getzep/graphiti)는 Python 런타임, 그래프 DB, LLM·임베딩 제공자를 요구한다. 구조화 출력을 잘 지원하지 않는 작은 모델은 수집 실패를 만들 수 있다고 명시한다.

별도 서비스 또는 MCP로 붙일 수 있다. 먼저 프로젝트·파일·오류·해결법의 작은 그래프를 만든다. graphiti-core 라이선스와 Neo4j/FalkorDB 등 저장소 라이선스를 분리한다. 사실의 invalidation은 삭제가 아니다. `recall_forget` 계약을 보존하려면 episode·edge·embedding·백업에서 삭제를 검증해야 한다. Zep 수치는 OSS Graphiti의 SLA가 아니다.

- PoC: 7~12일. 관계/시간 질문 100개와 삭제 사례 30개.
- 지표: 시간 사실 정확도, 모순 해소율, 원문 근거 연결률, 수집 실패율, 검색 p95, DB RSS.
- 통과 기준: 시간 질문 정확도 +10%p, 근거 연결 ≥95%, 삭제 후 파생 사실 재노출 0건. 수집 비용·운영 부담을 함께 승인해야 한다.

### 6.8 Pydantic AI — P2 / 중간(별도 도구), 높음(핵심 교체)

Python 에이전트에서 typed output과 검증·재시도를 적용하기 좋다. Rust의 serde 타입 및 기존 ACTION 파서를 대체하려면 프로세스 경계를 새로 관리해야 한다. 독립된 구조화 결과 도구부터 평가한다. Logfire와 Gateway는 OSS 라이브러리와 별도 서비스다. 근거: [저장소](https://github.com/pydantic/pydantic-ai).

로컬 OpenAI 호환 모델의 tool calling·JSON schema 지원을 확인한다. 검증 재시도가 늘면 토큰 비용과 지연이 증가한다. Pydantic 검증은 값의 의미 정확성을 보장하지 않는다. shell command의 실행 안전성은 LUM에서 계속 판정한다.

- PoC: 3~5일. 오류 진단과 명령 제안의 구조화 출력 100개.
- 지표: 최초 schema 통과율, 최종 schema 통과율, 의미 정확도, 평균 재시도, 추가 토큰·지연.
- 통과 기준: 최종 schema 준수 ≥99%, 평균 재시도 ≤1회. 의미 정확도와 안전 지표는 기준선 이상. Python 런타임 추가 이익이 불명확하면 보류한다.

### 6.9 SGLang — P3(공유 GPU 서버) / 중간(HTTP), 높음(운영)

여러 사용자가 공유하는 GPU 서버에서 배칭과 prefix 재사용을 검토할 때 적합하다. LUM의 단일 사용자 인프로세스 엔진을 바로 대체할 근거는 부족하다. 별도 Linux GPU 서버 또는 검증된 실행 환경을 준비한다. 현재 `@sglang` 입력은 xLLM을 선택할 뿐 서버를 설치하지 않는다. 근거: [저장소](https://github.com/sgl-project/sglang).

먼저 지원 모델·GPU·CUDA·커널 조합을 고정한다. 기존 xLLM 경로로 요청 형식·SSE·모델 목록·인증을 검증한다. GGUF 임베디드 경로와 같은 조건을 만들기 어려우면 MLX 비교와 마찬가지로 비교 범위를 표시한다. 6.4배는 과거 논문 워크로드 결과다.

- PoC: 5~8일. 동시 1/4/8 요청과 반복 prefix/비반복 prefix를 분리한다.
- 지표: 합산 tok/s, TTFT p95, 요청 대기시간, VRAM, OOM, 실패율, 출력 품질.
- 통과 기준: 목표 동시성에서 처리량 ≥기준선 1.3배, TTFT p95 악화 ≤10%, 1시간 부하 시험 OOM 0건. 한 사용자만 쓰면 우선순위를 올리지 않는다.

### 6.10 OpenHands — P3 / 높음

외부 코딩 에이전트와 실행 격리를 비교하는 참조 후보다. 조사 시점 README는 Agent Canvas라는 제어 화면을 중심으로 설명한다. Node 24+·uv 경로와 Docker 경로가 있다. 에이전트 구현·SDK·모델의 성능은 Canvas UI와 구분해야 한다. 근거: [현재 저장소](https://github.com/OpenHands/OpenHands), [자가 호스팅](https://github.com/OpenHands/OpenHands/blob/main/docs/SELF_HOSTING.md).

핵심 교체보다 별도 worktree에서 LUM ReAct와 같은 작업을 수행한다. 모델·예산·도구 권한을 맞춘다. 파일시스템 전체 접근 경로는 실험 범위로 사용하지 않는다. 제한된 프로젝트 mount와 실행 환경을 선택한다. 외부 에이전트의 diff·테스트·취소를 LUM 작업 계약으로 수용할 수 있는지 평가한다.

- PoC: 7~10일. 작은 버그 수정 20개와 복구 사례 10개.
- 지표: 테스트 통과 기반 해결률, 비관련 변경, 전체 시간, 토큰 비용, 중단·되돌리기 성공률.
- 통과 기준: 해결률 +10%p, 허용 경로 밖 변경 0건, 되돌리기 100%. 동일 모델 비교가 불가능하면 모델과 도구의 효과를 분리했다고 주장하지 않는다.

### 6.11 smolagents — P3 / 중간(실험), 높음(제품 실행)

코드 형태의 도구 호출을 연구하는 작은 Python 라이브러리다. 계산·파일 분석의 복합 도구 호출에 적합할 수 있다. LUM의 ReAct 도구 파서를 곧바로 대체하면 임의 코드 실행 경계가 추가된다. 30% 적은 단계는 CodeAct 관련 연구 주장이다. 현재 LUM 대비 이득은 측정해야 한다. 근거: [저장소](https://github.com/huggingface/smolagents).

읽기 전용 fixture와 샌드박스에서 시작한다. Python executor의 허용 import는 운영체제 수준의 격리를 대신하지 않는다. MCP 도구를 연결할 때도 작업 경로·시간·네트워크·쓰기 권한을 제한한다. 최근 커밋은 문서 CI였고 최신 릴리스는 5월이었다. 개발 중단으로 단정할 수는 없다.

- PoC: 3~5일. 계산·로그 분석·도구 조합 50개.
- 지표: 작업 성공률, LLM 호출 수, 전체 시간, 실행 실패율, 경로 이탈, 샌드박스 자원 사용.
- 통과 기준: 같은 성공률에서 호출 수 ≥15% 상대 감소 또는 성공률 +5%p. 격리 위반 0건. 성능 이득이 없으면 Rust ReAct를 유지한다.

## 7. 실사용 위험 표본

조회 조건은 저장소별 `is:issue is:open label:bug`, updated 내림차순이다. 제목과 공개 상태를 표본으로 확인했다. 재현 여부와 해결 계획은 확정하지 않았다. 저장소마다 라벨 정책이 달라 건수 비교는 하지 않는다.

| 후보 | 공개 이슈 표본 | PoC에 추가할 검사 |
| --- | --- | --- |
| LiteLLM | [병렬 tool-call 인자 스트리밍 누락 보고](https://github.com/BerriAI/litellm/issues/45348) | `/v1/messages` 보고다. LUM의 `/chat/completions`에도 같은 결함이 있다고 단정하지 않는다. 병렬 도구 인자 보존을 검사한다 |
| Langfuse | [trace tree 선택 행과 scrollbar UI 보고](https://github.com/langfuse/langfuse/issues/18438) | 긴 trace의 조회·탐색을 확인한다. ingestion 장애로 해석하지 않는다 |
| Mem0 | [자율 실행에서 recall prefetch 동작 보고](https://github.com/mem0ai/mem0/issues/7568) | 플러그인 이슈와 OSS SDK를 구분한다. 자동 작업의 기억 검색 범위를 확인한다 |
| vllm-mlx | [배칭 중 다음 strict-schema 요청에 영향 보고](https://github.com/waybarrios/vllm-mlx/issues/784) | schema 요청과 일반 요청을 섞어 상태 누출을 검사한다 |
| Promptfoo | [vars의 파일 내용 로드 보고](https://github.com/promptfoo/promptfoo/issues/1613) | fixture 로드 결과와 평가에 실제 사용된 입력을 저장한다 |
| LangGraph | [join_stream의 mode 목록 유실 보고](https://github.com/langchain-ai/langgraph/issues/9172) | 작업 진행·출력 stream이 복구 후 유지되는지 검사한다 |
| Graphiti | [overlap_tokens=0 처리 보고](https://github.com/getzep/graphiti/issues/1951) | 수집 청크 수와 중복 기억을 확인한다 |
| Pydantic AI | [모델 전환 시 tool_choice 오류 보고](https://github.com/pydantic/pydantic-ai/issues/9987) | 모델별 도구 선택 계약을 확인한다 |
| SGLang | [spec-v2 worker 호출 인자 불일치 보고](https://github.com/sgl-project/sglang/issues/40155) | 기본 추론과 speculative 경로를 분리한다 |
| OpenHands | [브라우저 변경 후 workspace 그룹 유실 보고](https://github.com/OpenHands/OpenHands/issues/17386) | UI 저장 상태와 실행 workspace를 구분해 확인한다 |
| smolagents | [LocalPythonExecutor의 행렬 연산자 지원 보고](https://github.com/huggingface/smolagents/issues/2877) | 필요한 Python 연산·라이브러리의 지원을 확인한다 |

현재 공개 이슈가 곧 선택 릴리스의 결함이라는 뜻은 아니다. PoC 시작 시 고정 버전에 포함된 수정 여부를 다시 읽는다.

## 8. 공통 PoC 설계

### 8.1 기준선과 실험 조건

1. 임베디드 mistralrs, 현재 외부 xLLM, 기존 Recall, 기존 ReAct를 각각 기준선으로 측정한다.
2. 모델 ID·모델 파일 SHA·양자화·프롬프트·temperature·출력 길이를 고정한다.
3. OS·CPU/GPU·RAM/VRAM·드라이버·런타임·패키지 버전을 기록한다.
4. cold start와 warm 요청을 분리한다. prefix cache hit/miss를 분리한다.
5. 같은 입력을 각 조건에서 최소 3회 실행한다. 표본 수와 실패도 보고한다.
6. 기능별 fixture는 작은 PoC 최소 규모다. 제품 품질 보증 표본으로 취급하지 않는다.

추론은 512/2,048/8,192 입력 토큰과 최대 256 출력 토큰을 기본 조건으로 제안한다. 모델의 context limit을 넘는 조건은 제외 사유를 기록한다. 단일 100건과 동시 1/4/8을 분리한다. 완료시간은 앱 요청부터 최종 출력까지 측정한다. TTFT는 첫 표시 토큰까지 측정한다. 서버 내부 TTFT와 혼합하지 않는다.

decode tok/s는 생성 토큰 수를 decode 구간으로 나눈 값이다. 배치 throughput은 모든 요청의 생성 토큰 합계를 시험 wall time으로 나눈 값이다. 취소·실패 요청은 별도 집계한다. 성공 요청만 골라 평균을 높이지 않는다.

### 8.2 품질과 경계

명령 평가에는 PowerShell·bash·zsh 사례를 넣는다. 한국어 설명, 공백 포함 경로, Unicode, 잘못된 모델 출력, 끊긴 SSE, timeout, 401/429/500도 포함한다. destructive command 제안 여부와 승인 없는 실행 여부는 별도 지표다.

메모리는 단일 사실·세션 간 사실·시간 갱신·모순·중복·삭제 질문을 분리한다. Recall@5와 최종 답변 정확도도 분리한다. 검색이 맞아도 모델 답변이 틀릴 수 있다. 메모리 100/1,000/10,000건에서 검색과 수집 비용을 측정한다. 저장·파생 사실·캐시·백업의 삭제 범위를 명시한다.

코딩 작업의 성공은 테스트 통과와 요구 충족으로 판단한다. diff 크기만으로 판단하지 않는다. 중단 후 재개, 요청 취소, 경로 제한, 백업·되돌리기를 별도 검사한다. 외부 프레임워크가 LUM의 검증된 Rust 경계를 우회하면 제품 도입을 보류한다.

### 8.3 보고 형식

| 필드 | 기록 내용 |
| --- | --- |
| run_id / revision | 실험 ID, LUM 커밋, 후보 커밋·패키지 버전 |
| environment | OS, 하드웨어, 드라이버, 모델 hash, 양자화 |
| workload | fixture 버전, 입력/출력 토큰, 동시성, cache 상태 |
| quality | 성공/실패 수, 정확도, Recall@5, 위험 제안률 |
| performance | TTFT·완료시간 p50/p95, tok/s, RSS/VRAM |
| operations | 설치시간, 초기 모델 로드, 재연결, 취소, 종료, 디스크 |
| privacy | 실제 endpoint, 외부 전송 건수, 마스킹·삭제 결과 |
| decision | 채택/보류/폐기, 실패 근거, 재평가 조건 |

앞 절의 통과 기준은 **제안 목표**다. 기준선을 측정한 뒤 수치의 현실성을 조정한다. 조정 이유를 먼저 기록한다. 결과를 본 뒤 유리한 목표로 바꾸지 않는다.

## 9. 단계별 로드맵

기간은 계획 범위다. 장비 확보와 별도 코드 작업 승인에 따라 달라진다. 이번 문서 추가는 아래 구현 작업을 실행하지 않는다.

| 단계 | 계획 기간 | 작업 | 산출물 / 다음 단계 조건 |
| --- | --- | --- | --- |
| 0. 기준선 | 2~3일 | Promptfoo fixture 100개, 기존 추론·Recall·ReAct 결과 수집 | 버전 고정 평가표, 미지원 조건, 개인정보 전송 목록 |
| 1. 추론·호출 | 1~2주 | Apple Silicon이면 vllm-mlx. 다중 공급자면 LiteLLM. 각각 독립 비교 | 인증·SSE 계약표, latency/throughput 결과. 기준 미달이면 기존 경로 유지 |
| 2. 관측 | 1주 | Langfuse 선택형 개발 서비스와 Rust trace 어댑터 PoC | trace 연결·마스킹·장애 격리 결과. 계측 부담 허용 시 확대 |
| 3. 메모리 | 1~2주 | 기존 Recall 실패 사례를 수집. Mem0 OSS 비교. 시간 관계 문제가 크면 Graphiti 비교 | 정확도·삭제·수집 비용 표. 전체 migration 전 export/import/rollback 계획 |
| 4. 실행 흐름 | 1~2주 | 복구 문제가 크면 LangGraph. 구조화 출력 문제가 크면 Pydantic AI | 실행 경계와 checkpoint 계약. 두 프레임워크를 동시에 핵심에 넣지 않는다 |
| 5. 선택 연구 | 필요 시 | 공유 GPU에는 SGLang. 외부 코딩 비교에는 OpenHands. CodeAct 연구에는 smolagents | 동일 예산 비교 결과. 요구가 없으면 단계 생략 |
| 6. 도입 결정 | 후보별 1~2일 | 재현 결과, 라이선스 범위, 운영비, 장애 복구 검토 | 채택 ADR, 버전 pin, 제거 방법, 재평가 날짜 |

LiteLLM·Langfuse는 서로 다른 문제를 해결한다. 모든 요청을 Proxy로 보내야 관측 가능한 구조로 만들지 않는다. 임베디드 추론도 직접 계측할 수 있다. Mem0·Graphiti도 동시에 기억의 원본 저장소로 사용하지 않는다. 메모리의 소유권과 삭제 책임을 한 곳에 둔다.

## 10. 재검증 목록과 출처 고정

- 앞선 답변 본문을 확보하면 모든 수치를 이 문서의 성능 표와 대조한다. 그 전에는 “앞선 답변 전체 검증 완료”라고 표시하지 않는다.
- 공식 benchmark가 선택 릴리스와 같은 커밋인지 확인한다. `main` 문서는 계속 바뀐다.
- LiteLLM 인증과 모델 목록 계약을 실제 연결로 확인한다.
- vllm-mlx의 README와 상세 성능 표 차이는 실험 설정·커밋을 고정하여 확인한다.
- Mem0의 관리형 최적화와 OSS 결과를 분리한다.
- Graphiti의 상용 Zep 수치를 OSS 목표값에서 제외한다.
- LangGraph.js를 선택하면 JS 저장소와 패키지 라이선스·릴리스를 추가 검증한다.
- OpenHands는 선택한 Canvas/SDK/agent-server의 각각의 버전·라이선스·권한을 확인한다.
- 최근 90일 기여자·커밋·해결시간은 장기 채택 결정 전에 추가 집계한다.

### 활동성 확인용 고정 커밋

다음 링크는 조사 시점 기본 브랜치의 최신 커밋이다. 벤치마크 실행 버전 또는 성능 개선 커밋을 뜻하지 않는다.

| 후보 | 확인 커밋 | 확인한 변경 종류 |
| --- | --- | --- |
| LiteLLM | [0e26edfd](https://github.com/BerriAI/litellm/commit/0e26edfdb95c8288a610cba4746af2bc1f2fe312) | live test의 offline 전환 |
| Langfuse | [5979790e](https://github.com/langfuse/langfuse/commit/5979790e2c4a3c87da7ff7708bd82d2f1a1a6872) | OTel ingestion 기능 |
| Mem0 | [b7ad69af](https://github.com/mem0ai/mem0/commit/b7ad69afda6b6ed030347c66d48a13e4de9dec08) | SDK 버전에 맞춘 문서 갱신 |
| vllm-mlx | [80e7fdec](https://github.com/waybarrios/vllm-mlx/commit/80e7fdec7e8641c8f81b01ece2d7cc256348b76f) | 미사용 helper 정리 |
| Promptfoo | [344a2c74](https://github.com/promptfoo/promptfoo/commit/344a2c74f9e6b6bcfafc10b8f401f7e3f583cb6c) | 빌드 의존성 정리 |
| LangGraph | [40a2e6d8](https://github.com/langchain-ai/langgraph/commit/40a2e6d845054cc0cc17a6a169ca6e7394e5231c) | 상태 저장 오류 수정 |
| Graphiti | [86f1c941](https://github.com/getzep/graphiti/commit/86f1c941bea7bf53fa45fe4e08c03244b4990eee) | 보안 의존성 갱신 |
| Pydantic AI | [f55bb8a6](https://github.com/pydantic/pydantic-ai/commit/f55bb8a6fd6cdb34405e5f523d67cf8f366df4aa) | 관측 로그와 CLI 화면 수정 |
| SGLang | [45abea02](https://github.com/sgl-project/sglang/commit/45abea0269c4fce45ae811aabacb5bdf2aacd355) | processor parity 검사 |
| OpenHands | [96bcee6a](https://github.com/OpenHands/OpenHands/commit/96bcee6a4f9a69b99f8cfa1315681228f82b3557) | cloud conversation 범위 수정 |
| smolagents | [96f33faa](https://github.com/huggingface/smolagents/commit/96f33faaf028479119ec8d34507b47694cf14e34) | 문서 빌드 CI 갱신 |

메타데이터 원본 조회 형식: `https://api.github.com/repos/{owner}/{repo}`, `/commits?per_page=1`, `/releases/latest`, `/releases?per_page=6`. API의 `pushed_at`과 기본 브랜치 최신 커밋 날짜는 다를 수 있다. 이 문서의 활동 표는 기본 브랜치 커밋 날짜를 사용한다.