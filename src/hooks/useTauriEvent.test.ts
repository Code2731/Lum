import { describe, expect, it, vi, beforeEach } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { useTauriEvent } from "./useTauriEvent";

const listenMock = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

describe("useTauriEvent", () => {
  beforeEach(() => {
    listenMock.mockReset();
  });

  it("마운트 시 구독하고 언마운트 시 해제한다", async () => {
    const unlisten = vi.fn();
    listenMock.mockResolvedValue(unlisten);

    const { unmount } = renderHook(() => useTauriEvent("test_event", () => {}));
    expect(listenMock).toHaveBeenCalledTimes(1);
    expect(listenMock.mock.calls[0][0]).toBe("test_event");

    unmount();
    await act(async () => {});
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("listen promise가 언마운트 후 resolve되면 즉시 해제한다", async () => {
    const unlisten = vi.fn();
    let resolveListen: ((fn: () => void) => void) | null = null;
    listenMock.mockImplementation(
      () => new Promise((resolve) => {
        resolveListen = resolve;
      }),
    );

    const { unmount } = renderHook(() => useTauriEvent("late_event", () => {}));
    unmount();

    await act(async () => {
      resolveListen?.(unlisten);
    });
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("핸들러가 바뀌어도 재구독하지 않고 최신 핸들러를 호출한다", () => {
    const unlisten = vi.fn();
    listenMock.mockResolvedValue(unlisten);
    const first = vi.fn();
    const second = vi.fn();

    const { rerender } = renderHook(
      ({ handler }) => useTauriEvent("handler_event", handler),
      { initialProps: { handler: first } },
    );
    rerender({ handler: second });

    const callback = listenMock.mock.calls[0][1] as (e: { payload: string }) => void;
    callback({ payload: "hello" });

    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledWith("hello", { payload: "hello" });
    expect(listenMock).toHaveBeenCalledTimes(1);
  });

  it("이벤트명이 바뀌면 이전 구독을 해제하고 새로 구독한다", async () => {
    const unlistenA = vi.fn();
    const unlistenB = vi.fn();
    listenMock
      .mockResolvedValueOnce(unlistenA)
      .mockResolvedValueOnce(unlistenB);

    const { rerender } = renderHook(
      ({ event }) => useTauriEvent(event, () => {}),
      { initialProps: { event: "event_a" } },
    );
    rerender({ event: "event_b" });
    await act(async () => {});

    expect(unlistenA).toHaveBeenCalledTimes(1);
    expect(listenMock).toHaveBeenCalledTimes(2);
    expect(listenMock.mock.calls[1][0]).toBe("event_b");
  });
});
