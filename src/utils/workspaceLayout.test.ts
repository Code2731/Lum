import { describe, expect, it } from "vitest";
import { defaultWorkspaceLayout, moveWorkspacePanel, parseWorkspaceLayout } from "./workspaceLayout";

describe("작업 공간 배치", () => {
  it("위치 교환 후 모든 패널과 크기를 보존한다", () => {
    const initial = defaultWorkspaceLayout();
    const moved = moveWorkspacePanel(initial, "terminal-a", 3);
    expect(moved.order).toEqual(["inspector", "terminal-b", "ai", "terminal-a"]);
    expect(moved.columns).toBe(initial.columns);
    expect(initial.order[0]).toBe("terminal-a");
    expect(parseWorkspaceLayout(JSON.stringify(moved))).toEqual(moved);
  });
  it.each([null, "{", '{"version":2}', JSON.stringify({
    version: 1, order: ["terminal-a", "terminal-a", "ai", "inspector"],
  }), JSON.stringify({ version: 1, order: ["terminal-a", "terminal-b", "ai", "unknown"] })])(
    "잘못된 저장값을 기본 배치로 복구한다: %s", raw => {
      expect(parseWorkspaceLayout(raw)).toEqual(defaultWorkspaceLayout());
    },
  );
  it("저장된 비율이 영역을 소진하지 않도록 제한한다", () => {
    const state = parseWorkspaceLayout(JSON.stringify({ ...defaultWorkspaceLayout(), columns: -4, rows: 999 }));
    expect(state.columns).toBe(25);
    expect(state.rows).toBe(75);
  });
  it.each([-1, 4, 1.5, Number.NaN])("유효하지 않은 위치는 무시한다: %s", slot => {
    const state = defaultWorkspaceLayout();
    expect(moveWorkspacePanel(state, "ai", slot)).toBe(state);
  });
});
