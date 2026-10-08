import { describe, it, expect, vi, beforeEach } from "vitest";
import { renderHook, act } from "@testing-library/react";
import {
  getReactAgentMeta,
  useReactAgent,
  type ReactStep,
} from "./useReactAgent";

const invokeMock = vi.fn();
const listeners: Array<(event: { payload: ReactStep }) => void> = [];

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (_event: string, cb: (event: { payload: ReactStep }) => void) => {
      listeners.push(cb);
      return () => {
        const idx = listeners.indexOf(cb);
        if (idx >= 0) listeners.splice(idx, 1);
      };
    },
  ),
}));

function emit(step: ReactStep) {
  const cb = listeners[listeners.length - 1];
  cb?.({ payload: step });
}

describe("useReactAgent — Phase 129 Plan/Act", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listeners.splice(0, listeners.length);
    invokeMock.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "react_agent_run") {
        const a = args as {
          mode?: "plan" | "act";
          toolWhitelist?: string[] | null;
          planId?: string | null;
        };
        if (a?.mode === "plan") {
          emit({
            kind: "action",
            content: 'read_file({"path":"src/main.rs"})',
            tool: "read_file",
          });
          emit({
            kind: "action",
            content: 'run_tests({"cwd":"."})',
            tool: "run_tests",
          });
          emit({ kind: "answer", content: "계획 수립 완료" });
        } else {
          emit({
            kind: "status",
            content: `act whitelist=${(a?.toolWhitelist ?? []).length}`,
          });
          emit({ kind: "answer", content: "실행 완료" });
        }
        return;
      }
      if (cmd === "react_agent_changes") return [];
      if (cmd === "react_agent_cancel") return;
      if (cmd === "react_agent_undo")
        return { restored: [], removed: [], errors: [] };
      return;
    });
  });

  it.each(["resolve", "reject"])(
    "취소된 이전 작업 %s 후 새 작업 상태와 리스너를 보존",
    async (outcome) => {
      let finishFirst!: () => void;
      let failFirst!: (error: Error) => void;
      let finishSecond!: () => void;
      let runCount = 0;
      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "react_agent_changes") return Promise.resolve([]);
        if (cmd !== "react_agent_run") return Promise.resolve();
        runCount++;
        return runCount === 1
          ? new Promise<void>((resolve, reject) => {
              finishFirst = resolve;
              failFirst = reject;
            })
          : new Promise<void>((resolve) => {
              finishSecond = resolve;
            });
      });
      const { result } = renderHook(() => useReactAgent());
      let first!: Promise<void>;
      let second!: Promise<void>;
      await act(async () => {
        first = result.current.runPlan("A", "/tmp/lum");
      });
      await act(async () => {
        result.current.cancel();
        second = result.current.runPlan("B", "/tmp/lum");
      });
      expect(runCount).toBe(1);
      await act(async () => {
        if (outcome === "resolve") finishFirst();
        else failFirst(new Error("old failure"));
        await first;
      });
      expect(runCount).toBe(2);
      expect(result.current.state.goal).toBe("B");
      expect(result.current.state.status).toBe("running");
      expect(listeners).toHaveLength(1);
      await act(async () => {
        emit({
          kind: "answer",
          content: "old delayed event",
          run_id: "old-run",
        });
      });
      expect(result.current.state.status).toBe("running");
      expect(result.current.state.answer).toBe("");
      await act(async () => {
        emit({ kind: "answer", content: "B answer" });
        finishSecond();
        await second;
      });
      expect(result.current.state.answer).toBe("B answer");
      expect(
        result.current.state.steps.some((s) =>
          s.content.includes("old failure"),
        ),
      ).toBe(false);
      expect(listeners).toHaveLength(0);
    },
  );

  it("부분 복원 실패 후 남은 변경을 갱신하고 재시도한다", async () => {
    const remaining = {
      path: "/tmp/lum/a.ts",
      rel_path: "a.ts",
      kind: "modified",
      risk: "medium",
    };
    let undone = false;
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "react_agent_changes") return undone ? [] : [remaining];
      if (cmd === "react_agent_undo") {
        if (!undone) {
          undone = true;
          return { restored: [], removed: [], errors: ["locked"] };
        }
        return { restored: [remaining.path], removed: [], errors: [] };
      }
    });
    const { result } = renderHook(() => useReactAgent());
    await act(async () => {
      await result.current.runAct("A", "/tmp/lum");
    });
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "react_agent_changes") return [remaining];
      if (cmd === "react_agent_undo")
        return { restored: [], removed: [], errors: ["locked"] };
    });
    await act(async () => {
      await result.current.undo();
    });
    expect(result.current.state.changes).toEqual([remaining]);
    expect(result.current.state.undoReport?.errors).toEqual(["locked"]);
    invokeMock.mockImplementation(async () => ({
      restored: [remaining.path],
      removed: [],
      errors: [],
    }));
    await act(async () => {
      await result.current.undo();
    });
    expect(result.current.state.changes).toEqual([]);
  });

  it("reset 뒤 이전 작업이 완료돼도 idle 상태를 유지", async () => {
    let finish!: () => void;
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "react_agent_run"
        ? new Promise<void>((resolve) => {
            finish = resolve;
          })
        : Promise.resolve(cmd === "react_agent_changes" ? [] : undefined),
    );
    const { result } = renderHook(() => useReactAgent());
    let run!: Promise<void>;
    await act(async () => {
      run = result.current.runPlan("A", "/tmp/lum");
    });
    act(() => {
      result.current.reset();
    });
    await act(async () => {
      finish();
      await run;
    });
    expect(result.current.state.status).toBe("idle");
    expect(result.current.state.steps).toEqual([]);
    expect(listeners).toHaveLength(0);
  });

  it("종료 대기 중인 다음 작업을 취소하면 실행하지 않는다", async () => {
    let finish!: () => void;
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "react_agent_run"
        ? new Promise<void>((resolve) => {
            finish = resolve;
          })
        : Promise.resolve(cmd === "react_agent_changes" ? [] : undefined),
    );
    const { result } = renderHook(() => useReactAgent());
    let first!: Promise<void>;
    let second!: Promise<void>;
    await act(async () => {
      first = result.current.runPlan("A", "/tmp/lum");
    });
    await act(async () => {
      result.current.cancel();
      second = result.current.runPlan("B", "/tmp/lum");
      result.current.cancel();
    });
    await act(async () => {
      finish();
      await first;
      await second;
    });
    expect(
      invokeMock.mock.calls.filter((call) => call[0] === "react_agent_run"),
    ).toHaveLength(1);
    expect(result.current.state.status).toBe("cancelled");
    expect(listeners).toHaveLength(0);
  });

  it("idle/실행 상태를 메타로 요약한다", () => {
    expect(
      getReactAgentMeta({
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
      }),
    ).toEqual({
      title: "React Agent 대기 중",
      badges: ["먼저 goal 입력", "다음 계획/실행", "마지막 변경 검토"],
      helper:
        "코드 작업 goal을 시작하면 계획 수립, 실행, 변경 검토, 되돌리기 흐름으로 이어집니다.",
    });

    expect(
      getReactAgentMeta({
        status: "running",
        mode: "act",
        goal: "버그 수정",
        cwd: "/tmp/lum",
        planId: "plan-1",
        backend: null,
        model: null,
        plannedTools: ["read_file"],
        steps: [{ kind: "action", content: "run", tool: "shell" }],
        answer: "",
        changes: [
          {
            path: "/tmp/lum/a.ts",
            rel_path: "a.ts",
            kind: "modified",
            risk: "medium",
          },
        ],
        undoing: false,
        undoReport: null,
      }),
    ).toEqual({
      title: "React Agent running",
      badges: ["모드 act", "스텝 1개", "변경 1개"],
      helper:
        "계획, 실행, 변경 추적 결과를 바탕으로 다음 승인이나 되돌리기 결정을 이어갈 수 있습니다.",
    });
  });

  it("runPlan → 읽기 도구만 수집하고 runAct는 whitelist 없이 실행", async () => {
    const { result } = renderHook(() => useReactAgent());

    await act(async () => {
      await result.current.runPlan("utils.rs 함수 수정 계획", "/tmp/lum");
    });
    expect(result.current.state.mode).toBe("plan");
    expect(result.current.state.status).toBe("done");
    expect(result.current.state.plannedTools).toEqual(["read_file"]);
    expect(result.current.state.planId).toBeTruthy();

    const firstCall = invokeMock.mock.calls.find(
      (c) => c[0] === "react_agent_run",
    );
    expect(firstCall?.[1]).toMatchObject({
      mode: "plan",
      goal: "utils.rs 함수 수정 계획",
      cwd: "/tmp/lum",
      applyConfigWhitelist: false,
    });

    await act(async () => {
      await result.current.runAct(
        result.current.state.goal,
        result.current.state.cwd,
        result.current.state.planId,
        result.current.state.backend,
        result.current.state.model,
        null,
      );
    });
    expect(result.current.state.mode).toBe("act");
    expect(result.current.state.status).toBe("done");
    expect(result.current.state.answer).toContain("실행 완료");

    const runCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "react_agent_run",
    );
    expect(runCalls).toHaveLength(2);
    expect(runCalls[1]?.[1]).toMatchObject({
      mode: "act",
      toolWhitelist: null,
      planId: expect.any(String),
      applyConfigWhitelist: false,
    });
  });

  it("runAct에서 whitelist 미전달이면 config whitelist 사용을 끈다", async () => {
    const { result } = renderHook(() => useReactAgent());
    await act(async () => {
      await result.current.runAct(
        "goal",
        "/tmp/lum",
        "plan-1",
        null,
        null,
        null,
        false,
      );
    });
    const runCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "react_agent_run",
    );
    const last = runCalls[runCalls.length - 1];
    expect(last?.[1]).toMatchObject({
      mode: "act",
      toolWhitelist: null,
      applyConfigWhitelist: false,
      planId: "plan-1",
    });
  });

  it("runAct에서 applyConfigWhitelist를 생략해도 config whitelist를 쓰지 않는다", async () => {
    const { result } = renderHook(() => useReactAgent());
    await act(async () => {
      await result.current.runAct(
        "goal",
        "/tmp/lum",
        "plan-1",
        null,
        null,
        null,
      );
    });
    const runCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "react_agent_run",
    );
    const last = runCalls[runCalls.length - 1];
    expect(last?.[1]).toMatchObject({
      mode: "act",
      toolWhitelist: null,
      applyConfigWhitelist: false,
      planId: "plan-1",
    });
  });

  it("start에 backend/model 전달 시 react_agent_run payload로 전달", async () => {
    const { result } = renderHook(() => useReactAgent());
    await act(async () => {
      await result.current.start(
        "로그인 버그 수정",
        "/tmp/lum",
        "local",
        "Qwen2.5-Coder-7B",
      );
    });
    const runCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "react_agent_run",
    );
    const first = runCalls[0];
    expect(first?.[1]).toMatchObject({
      mode: "plan",
      backend: "local",
      model: "Qwen2.5-Coder-7B",
      applyConfigWhitelist: false,
    });
  });
});
