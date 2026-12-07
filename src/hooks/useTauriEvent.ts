import { useEffect, useRef } from "react";
import { listen, type Event } from "@tauri-apps/api/event";

/**
 * Tauri 이벤트 구독 공용 훅.
 *
 * 기존에는 파일마다 `listen(...).then(push)` / `disposed` 가드를 제각각 구현해
 * 언마운트 중 promise가 resolve되면 리스너가 누수되는 클래스 버그가 반복됐다.
 * 이 훅은 다음을 보장한다:
 * - 핸들러는 ref로 최신 값을 사용 — 콜백 변경 시 재구독하지 않는다.
 * - 언마운트/이벤트명 변경 시 반드시 unlisten.
 * - listen promise가 늦게 resolve되면 즉시 해제.
 */
export function useTauriEvent<T>(
  event: string,
  handler: (payload: T, event: Event<T>) => void,
) {
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    listen<T>(event, (e) => {
      handlerRef.current(e.payload, e);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
      unlisten = null;
    };
  }, [event]);
}
