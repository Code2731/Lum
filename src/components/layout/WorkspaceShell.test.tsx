import { useEffect, useState } from "react";
import { fireEvent, render, screen, cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import WorkspaceShell from "./WorkspaceShell";
import { WORKSPACE_PANEL_IDS, WORKSPACE_LAYOUT_KEY } from "../../utils/workspaceLayout";

afterEach(() => { cleanup(); localStorage.clear(); vi.restoreAllMocks(); });

describe("공통 작업 공간 프레임", () => {
  it("위치와 크기를 바꾸거나 초기화해도 실행 중인 패널을 재마운트하지 않는다", () => {
    const mounted = vi.fn();
    const removed = vi.fn();
    function Session({ id }: { id: string }) {
      const [value, setValue] = useState("");
      useEffect(() => { mounted(id); return () => removed(id); }, [id]);
      return <input aria-label={`${id} 세션`} value={value} onChange={e => setValue(e.target.value)} />;
    }
    render(<WorkspaceShell panels={WORKSPACE_PANEL_IDS.map(id => ({ id, title: id, content: <Session id={id} /> }))} />);
    const input = screen.getByLabelText("terminal-a 세션");
    fireEvent.change(input, { target: { value: "실행 중인 명령" } });
    fireEvent.change(screen.getByLabelText("terminal-a 위치"), { target: { value: "3" } });
    fireEvent.change(screen.getByLabelText("작업 공간 열 비율"), { target: { value: "70" } });
    expect(screen.getByLabelText("terminal-a 세션")).toBe(input);
    expect(input).toHaveValue("실행 중인 명령");
    expect(mounted).toHaveBeenCalledTimes(4);
    expect(removed).not.toHaveBeenCalled();
    expect(JSON.parse(localStorage.getItem(WORKSPACE_LAYOUT_KEY)!)).toMatchObject({ columns: 70 });
    fireEvent.click(screen.getByText("배치 초기화"));
    expect(input).toHaveValue("실행 중인 명령");
    expect(removed).not.toHaveBeenCalled();
  });
  it("다시 열면 저장한 위치와 비율을 복원한다", () => {
    const panels = WORKSPACE_PANEL_IDS.map(id => ({ id, title: id, content: id }));
    const first = render(<WorkspaceShell panels={panels} />);
    fireEvent.change(screen.getByLabelText("ai 위치"), { target: { value: "0" } });
    fireEvent.change(screen.getByLabelText("작업 공간 행 비율"), { target: { value: "45" } });
    first.unmount();
    render(<WorkspaceShell panels={panels} />);
    expect(screen.getByLabelText("ai 위치")).toHaveValue("0");
    expect(screen.getByLabelText("작업 공간 행 비율")).toHaveValue("45");
  });
  it("저장 실패에도 화면 배치를 적용하고 실패 상태를 표시한다", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("저장 불가"); });
    render(<WorkspaceShell panels={WORKSPACE_PANEL_IDS.map(id => ({ id, title: id, content: id }))} />);
    fireEvent.change(screen.getByLabelText("ai 위치"), { target: { value: "0" } });
    expect(screen.getByLabelText("ai 위치")).toHaveValue("0");
    expect(screen.getByRole("status")).toHaveTextContent("배치를 저장하지 못했습니다");
  });
});
