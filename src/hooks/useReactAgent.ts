import { useState, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AiBackend } from "../utils/inputRouter";

export interface ReactStep {
  run_id?: string | null;
  // file_change: 쓰기 도구 성공 시 emit — 프론트 changes 동기화 트리거.
  kind:
    | "thought"
    | "action"
    | "observation"
    | "answer"
    | "error"
    | "status"
    | "file_change";
  content: string;
  tool?: string;
  step?: number;
}

export type ReactStatus = "idle" | "running" | "done" | "error" | "cancelled";
export type ReactMode = "plan" | "act";

// 백엔드 ChangeRisk와 매칭 — serde rename_all = "lowercase".
export type ChangeRisk = "low" | "medium" | "high";
export type ChangeKind = "created" | "modified" | "deleted";

export interface ChangeInfo {
  path: string;
  rel_path: string;
  kind: ChangeKind;
  risk: ChangeRisk;
}

export interface UndoReport {
  restored: string[];
  removed: string[];
  errors: string[];
}

export interface ReactAgentState {
  status: ReactStatus;
  mode: ReactMode;
  goal: string;
  cwd: string;
  planId: string | null;
  backend: AiBackend | null;
  model: string | null;
  plannedTools: string[];
  steps: ReactStep[];
  answer: string;
  changes: ChangeInfo[];
  undoing: boolean;
  undoReport: UndoReport | null;
}

export interface ReactAgentMeta {
  title: string;
  badges: [string, string, string];
  helper: string;
}

export function getReactAgentMeta(state: ReactAgentState): ReactAgentMeta {
  const changeCount = state.changes.length;
  const stepCount = state.steps.length;

  if (state.status === "idle") {
    return {
      title: "React Agent 대기 중",
      badges: ["먼저 goal 입력", "다음 계획/실행", "마지막 변경 검토"],
      helper:
        "코드 작업 goal을 시작하면 계획 수립, 실행, 변경 검토, 되돌리기 흐름으로 이어집니다.",
    };
  }

  return {
    title: `React Agent ${state.status}`,
    badges: [
      `모드 ${state.mode}`,
      `스텝 ${stepCount}개`,
      changeCount > 0 ? `변경 ${changeCount}개` : "변경 없음",
    ],
    helper: state.undoing
      ? "현재 변경 사항을 되돌리는 중입니다."
      : state.undoReport
        ? `되돌리기 결과 · 복원 ${state.undoReport.restored.length}개 / 삭제 ${state.undoReport.removed.length}개 / 오류 ${state.undoReport.errors.length}개`
        : "계획, 실행, 변경 추적 결과를 바탕으로 다음 승인이나 되돌리기 결정을 이어갈 수 있습니다.",
  };
}

// 백엔드 Plan 모드 정책과 같은 차단 목록.
// Plan 중 LLM이 실행/쓰기 도구를 환각 호출해도 승인 후보로 표시하지 않는다.
const PLAN_BLOCKED_TOOLS = new Set([
  "shell",
  "run_tests",
  "write_file",
  "apply_patch",
  "delete_file",
  "mcp",
  "screenshot",
  "mouse",
  "click",
  "type",
  "key_combo",
  "scroll",
]);

function isPlanVisibleTool(tool: string): boolean {
  return !PLAN_BLOCKED_TOOLS.has(tool);
}

/// path/kind/risk 셋만 비교 — 백엔드가 같은 entries에서 결정적으로 같은 ChangeInfo를 반환하므로 충분.
function sameChanges(a: ChangeInfo[], b: ChangeInfo[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (
      a[i].path !== b[i].path ||
      a[i].kind !== b[i].kind ||
      a[i].risk !== b[i].risk
    ) {
      return false;
    }
  }
  return true;
}

function normalizeChanges(changes: ChangeInfo[]): ChangeInfo[] {
  return [...changes].sort((a, b) => {
    const relPathCmp = a.rel_path.localeCompare(b.rel_path);
    if (relPathCmp !== 0) {
      return relPathCmp;
    }
    return a.path.localeCompare(b.path);
  });
}

export function useReactAgent() {
  const [state, setState] = useState<ReactAgentState>({
    status: "idle",
    mode: "plan",
    goal: "",
    cwd: "",
    planId: null,
    backend: null,
    model: null,
    plannedTools: [],
    steps: [],
    answer: "",
    changes: [],
    undoing: false,
    undoReport: null,
  });

  const unlistenRef = useRef<UnlistenFn | null>(null);
  const generationRef = useRef(0);
  const cancelledGenerationRef = useRef<number | null>(null);
  const runIdRef = useRef<string | null>(null);
  const runDoneRef = useRef<Promise<void> | null>(null);

  // 백엔드 react_agent_changes를 호출해 위험도 분류 포함된 최신 상태 동기화.
  // 동일 list면 setState skip — file_change 이벤트 폭주 시 패널 무의미 리렌더 차단.
  const refreshChanges = useCallback(
    async (generation = generationRef.current) => {
      try {
        const list = await invoke<ChangeInfo[]>("react_agent_changes");
        if (generation !== generationRef.current) return;
        const sorted = normalizeChanges(list);
        setState((prev) =>
          sameChanges(prev.changes, sorted)
            ? prev
            : { ...prev, changes: sorted },
        );
      } catch {
        // 백엔드 미응답 시 조용히 skip — 변경 사항 표시는 best-effort.
      }
    },
    [],
  );

  const runInternal = useCallback(
    async (
      goal: string,
      cwd: string,
      mode: ReactMode,
      backend?: AiBackend | null,
      model?: string | null,
      toolWhitelist?: string[] | null,
      applyConfigWhitelist?: boolean,
      planId?: string | null,
    ) => {
      const generation = ++generationRef.current;
      // 취소 응답이 돌아올 때까지 기다려 백엔드의 이전 실행과 겹치지 않는다.
      await runDoneRef.current;
      if (
        generation !== generationRef.current ||
        cancelledGenerationRef.current === generation
      )
        return;
      let finishRun!: () => void;
      runDoneRef.current = new Promise<void>((resolve) => {
        finishRun = resolve;
      });
      let unlisten: UnlistenFn | null = null;
      const runId = `react-${Date.now()}-${generation}-${Math.random().toString(36).slice(2)}`;
      runIdRef.current = runId;
      // 이전 리스너 정리
      unlistenRef.current?.();
      unlistenRef.current = null;

      setState({
        status: "running",
        mode,
        goal,
        cwd,
        planId: planId ?? null,
        backend: backend ?? null,
        model: model ?? null,
        plannedTools: [],
        steps: [],
        answer: "",
        changes: [],
        undoing: false,
        undoReport: null,
      });

      // react_event 리스너 등록
      try {
        unlisten = await listen<ReactStep>("react_event", (event) => {
          if (generation !== generationRef.current) return;
          if (cancelledGenerationRef.current === generation) return;
          if (event.payload.run_id && event.payload.run_id !== runId) return;
          const step = event.payload;
          setState((prev) => {
            if (step.kind === "answer") {
              return {
                ...prev,
                status: "done",
                answer: step.content,
                steps: [...prev.steps, step],
              };
            }
            if (step.kind === "error") {
              return {
                ...prev,
                status: "error",
                steps: [...prev.steps, step],
              };
            }
            if (
              step.kind === "action" &&
              step.tool &&
              prev.mode === "plan" &&
              isPlanVisibleTool(step.tool)
            ) {
              const has = prev.plannedTools.includes(step.tool);
              return {
                ...prev,
                steps: [...prev.steps, step],
                plannedTools: has
                  ? prev.plannedTools
                  : [...prev.plannedTools, step.tool],
              };
            }
            return { ...prev, steps: [...prev.steps, step] };
          });
          // file_change 이벤트는 백엔드 changes 동기화 트리거.
          if (step.kind === "file_change") {
            refreshChanges(generation);
          }
        });
        if (
          generation !== generationRef.current ||
          cancelledGenerationRef.current === generation
        )
          return;
        unlistenRef.current = unlisten;

        await invoke("react_agent_run", {
          goal,
          cwd,
          mode,
          backend: backend ?? null,
          model: model ?? null,
          toolWhitelist: toolWhitelist ?? null,
          applyConfigWhitelist: applyConfigWhitelist ?? false,
          planId: planId ?? null,
          runId,
        });
        if (
          generation !== generationRef.current ||
          cancelledGenerationRef.current === generation
        )
          return;
        setState((prev) =>
          prev.status === "running" ? { ...prev, status: "done" } : prev,
        );
      } catch (e) {
        if (
          generation !== generationRef.current ||
          cancelledGenerationRef.current === generation
        )
          return;
        setState((prev) => ({
          ...prev,
          status: "error",
          steps: [...prev.steps, { kind: "error", content: String(e) }],
        }));
      } finally {
        unlisten?.();
        if (unlistenRef.current === unlisten) unlistenRef.current = null;
        // 종료 시점에 changes 마지막 동기화 — file_change 이벤트 race 보강.
        await refreshChanges(generation);
        finishRun();
        if (runIdRef.current === runId) runIdRef.current = null;
        if (generation === generationRef.current) runDoneRef.current = null;
      }
    },
    [refreshChanges],
  );

  const runPlan = useCallback(
    async (
      goal: string,
      cwd: string,
      backend?: AiBackend,
      model?: string | null,
    ) => {
      const pid = `plan-${Date.now()}`;
      await runInternal(goal, cwd, "plan", backend, model, null, false, pid);
    },
    [runInternal],
  );

  const runAct = useCallback(
    async (
      goal: string,
      cwd: string,
      planId?: string | null,
      backend?: AiBackend | null,
      model?: string | null,
      toolWhitelist?: string[] | null,
      applyConfigWhitelist?: boolean,
    ) => {
      await runInternal(
        goal,
        cwd,
        "act",
        backend,
        model,
        toolWhitelist,
        applyConfigWhitelist ?? false,
        planId ?? null,
      );
    },
    [runInternal],
  );

  const start = useCallback(
    async (
      goal: string,
      cwd: string,
      backend?: AiBackend,
      model?: string | null,
    ) => {
      await runPlan(goal, cwd, backend, model);
    },
    [runPlan],
  );

  const cancel = useCallback(() => {
    cancelledGenerationRef.current = generationRef.current;
    if (runIdRef.current)
      invoke("react_agent_cancel", { runId: runIdRef.current }).catch(() => {});
    setState((prev) => ({ ...prev, status: "cancelled" }));
    unlistenRef.current?.();
    unlistenRef.current = null;
  }, []);

  // 복원 실패 항목은 재시도할 수 있도록 변경 목록에 남긴다.
  const undo = useCallback(async () => {
    setState((prev) => ({ ...prev, undoing: true }));
    try {
      const report = await invoke<UndoReport>("react_agent_undo");
      setState((prev) => ({
        ...prev,
        undoing: false,
        undoReport: report,
        changes: report.errors.length > 0 ? prev.changes : [],
      }));
      if (report.errors.length > 0) await refreshChanges();
      return report;
    } catch (e) {
      setState((prev) => ({
        ...prev,
        undoing: false,
        undoReport: { restored: [], removed: [], errors: [String(e)] },
      }));
      throw e;
    }
  }, [refreshChanges]);

  const reset = useCallback(() => {
    ++generationRef.current;
    if (runIdRef.current)
      invoke("react_agent_cancel", { runId: runIdRef.current }).catch(() => {});
    unlistenRef.current?.();
    unlistenRef.current = null;
    setState({
      status: "idle",
      mode: "plan",
      goal: "",
      cwd: "",
      planId: null,
      backend: null,
      model: null,
      plannedTools: [],
      steps: [],
      answer: "",
      changes: [],
      undoing: false,
      undoReport: null,
    });
  }, []);

  return { state, start, runPlan, runAct, cancel, reset, undo };
}
