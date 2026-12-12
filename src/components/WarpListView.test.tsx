import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { isPointerOutsideTargets } from "../utils/pointerGuard";
import WarpListView from "./WarpListView";

// jsdom은 Virtuoso의 측정 기반 가상화를 지원하지 않으므로, 테스트에서는
// 모든 행을 렌더하는 경량 목으로 대체한다(실제 스크롤 동작은 브라우저에서 검증).
vi.mock("react-virtuoso", () => ({
  Virtuoso: ({ data, itemContent }: any) => (
    <div data-testid="virtuoso-mock">
      {data.map((item: any, index: number) => (
        <div key={index}>{itemContent(index, item)}</div>
      ))}
    </div>
  ),
}));

const now = Date.now();

describe("WarpListView pointer outside helper", () => {
  it("target이 null이면 안전하게 false를 반환한다", () => {
    expect(isPointerOutsideTargets(null, [])).toBe(false);
  });

  it("모든 대상 바깥일 때만 true를 반환한다", () => {
    const container = document.createElement("div");
    const child = document.createElement("button");
    const outside = document.createElement("span");
    container.appendChild(child);
    document.body.appendChild(container);
    document.body.appendChild(outside);

    expect(isPointerOutsideTargets(child, [container])).toBe(false);
    expect(isPointerOutsideTargets(outside, [container])).toBe(true);
    expect(isPointerOutsideTargets(outside, [null, undefined])).toBe(true);
  });
});

describe("WarpListView overview states", () => {
  it("빈 상태에서 작업 흐름 안내를 보여준다", () => {
    render(<WarpListView blocks={[]} />);

    expect(screen.getByLabelText("명령 블록 빈 상태")).toBeInTheDocument();
    expect(screen.getByText("명령 실행")).toBeInTheDocument();
    expect(screen.getByText("블록 생성")).toBeInTheDocument();
    expect(screen.getByText("결과 검토")).toBeInTheDocument();
  });

  it("빈 목록에서 블록이 추가되어도 훅 순서가 유지된다", () => {
    const block = {
      id: "b1",
      command: "echo hi",
      output: "hi",
      exitCode: 0,
      startedAt: now - 1000,
      endedAt: now,
    };
    const { unmount } = render(<WarpListView blocks={[]} />);
    expect(screen.getByLabelText("명령 블록 빈 상태")).toBeInTheDocument();
    unmount();

    render(<WarpListView blocks={[block]} />);
    expect(screen.getByLabelText("명령 블록 리스트")).toBeInTheDocument();
    expect(screen.getByText("표시 1/1")).toBeInTheDocument();
  });

  it("상단 검색/필터 영역에 흐름 안내와 표시 건수를 보여준다", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b-top",
            command: "echo hello",
            output: "hello",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    expect(screen.getByLabelText("명령 블록 리스트")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "블록 검색" })).toBeInTheDocument();
    expect(screen.getByText("전체 탐색")).toBeInTheDocument();
    expect(screen.getByText("상태 전체")).toBeInTheDocument();
    expect(screen.getByText("전체 표시")).toBeInTheDocument();
    expect(screen.getByText("표시 1/1")).toBeInTheDocument();
  });
});

describe("WarpListView block search navigation", () => {
  const blocks = [
    {
      id: "b1",
      command: "echo foo",
      output: "foo bar foo baz",
      exitCode: 0,
      startedAt: now - 1000,
      endedAt: now,
    },
  ];

  it("Enter/Shift+Enter로 매치 커서 이동", () => {
    const { container } = render(<WarpListView blocks={blocks} onExecute={vi.fn()} />);
    const header = container.querySelector(".cursor-pointer");
    expect(header).toBeTruthy();
    fireEvent.click(header!);
    const input = screen.getByPlaceholderText("블록 내 검색");
    fireEvent.change(input, { target: { value: "foo" } });
    expect(screen.getByText("1/2")).toBeInTheDocument();

    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2/2")).toBeInTheDocument();

    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(screen.getByText("1/2")).toBeInTheDocument();
  });

  it("F3/Shift+F3로 매치 커서 이동", () => {
    const { container } = render(<WarpListView blocks={blocks} onExecute={vi.fn()} />);
    const header = container.querySelector(".cursor-pointer");
    expect(header).toBeTruthy();
    fireEvent.click(header!);
    const input = screen.getByPlaceholderText("블록 내 검색");
    fireEvent.change(input, { target: { value: "foo" } });
    fireEvent.focus(input);
    expect(screen.getByText("1/2")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "F3" });
    expect(screen.getByText("2/2")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "F3", shiftKey: true });
    expect(screen.getByText("1/2")).toBeInTheDocument();
  });
});

describe("WarpListView delta actions", () => {
  const blocks = [
    {
      id: "b2",
      command: "npm test",
      output: "old line\nshared",
      exitCode: 1,
      startedAt: now - 3000,
      endedAt: now - 2000,
    },
  ];

  it("Diff 복사가 비교 텍스트를 클립보드에 복사", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "+ new line | - old line",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByText("Δ +1/-1"));
    fireEvent.click(screen.getByRole("button", { name: "복사 Diff" }));

    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("command: npm test");
    expect(copied).toContain("+ new line");
    expect(copied).toContain("- old line");
  });

  it("AI 해석이 diff payload를 상위 콜백으로 전달", () => {
    const onExplainDiff = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onExplainDiff={onExplainDiff}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByText("Δ +1/-1"));
    fireEvent.click(screen.getByRole("button", { name: "AI 해석" }));

    expect(onExplainDiff).toHaveBeenCalledTimes(1);
    expect(String(onExplainDiff.mock.calls[0]?.[0] ?? "")).toContain("command: npm test");
  });

  it("Cmd/Ctrl+Shift+[ ] 단축키로 비교 블록 탐색", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.keyDown(window, { key: "]", ctrlKey: true, shiftKey: true });
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "[", ctrlKey: true, shiftKey: true });
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
  });

  it("Cmd/Ctrl+Alt+Shift+[ ] 단축키는 비교 블록 탐색이 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ +1/-1" }));
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "]", ctrlKey: true, shiftKey: true, altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
    expect(screen.queryByText("재시도+비교 · +2 / -0")).not.toBeInTheDocument();
  });

  it("Δ 팝오버는 바깥 클릭으로 닫힘", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByText("Δ +1/-1"));
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    expect(screen.queryByText(/재시도\+비교/)).not.toBeInTheDocument();
  });

  it("Δ 팝오버 내부 포인터 다운은 바깥 클릭으로 처리되지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByText("Δ +1/-1"));
    const heading = screen.getByText(/재시도\+비교/);
    fireEvent.pointerDown(heading);
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
  });

  it("Δ 팝오버는 Escape로 닫힘", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByText("Δ +1/-1"));
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByText(/재시도\+비교/)).not.toBeInTheDocument();
  });
  it("Δ 팝오버에서 Escape는 상위 키 핸들러로 전파되지 않음", () => {
    const onParentEscape = vi.fn();
    const onParentKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onParentEscape();
      }
    };

    try {
      render(
        <WarpListView
          blocks={blocks}
          compareResultByBlock={{
            b2: {
              added: 1,
              removed: 1,
              preview: "",
              addedLines: ["new line"],
              removedLines: ["old line"],
              comparedAt: now,
            },
          }}
        />,
      );

      fireEvent.click(screen.getByText("Δ +1/-1"));
      expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
      window.addEventListener("keydown", onParentKeyDown);
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByText(/재시도\+비교/)).not.toBeInTheDocument();
      expect(onParentEscape).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", onParentKeyDown);
    }
  });

  it("Δ 팝오버에서 Escape로 닫히면 버튼에 포커스를 돌려준다", async () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    const deltaButton = screen.getByRole("button", { name: "Δ +1/-1" });
    fireEvent.click(deltaButton);
    expect(screen.getByText(/재시도\+비교/)).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });

    await waitFor(() => {
      expect(deltaButton).toHaveFocus();
    });
  });

  it("Δ Timeline에서 Jump로 해당 비교 팝오버를 연다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 5000,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "점프" })[0]);
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
  });

  it("Δ Timeline은 Escape로 닫힘", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByText("최근 비교 히스토리")).not.toBeInTheDocument();
  });

  it("Δ Timeline 내부 포인터 다운은 바깥 클릭으로 처리되지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const panelTitle = screen.getByText("최근 비교 히스토리");
    fireEvent.pointerDown(panelTitle);
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
  });
  it("Δ Timeline에서 Escape는 상위 키 핸들러로 전파되지 않음", () => {
    const onParentEscape = vi.fn();
    const onParentKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onParentEscape();
      }
    };

    try {
      render(
        <WarpListView
          blocks={blocks}
          compareResultByBlock={{
            b2: {
              added: 1,
              removed: 1,
              preview: "",
              addedLines: ["new line"],
              removedLines: ["old line"],
              comparedAt: now,
            },
          }}
        />,
      );

      fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
      expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
      window.addEventListener("keydown", onParentKeyDown);
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByText("최근 비교 히스토리")).not.toBeInTheDocument();
      expect(onParentEscape).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", onParentKeyDown);
    }
  });

  it("Δ Timeline에서 재시도+비교 액션이 콜백을 호출", () => {
    const onRetryWithDiff = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onRetryWithDiff={onRetryWithDiff}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "재시도+비교" }));
    expect(onRetryWithDiff).toHaveBeenCalledTimes(1);
    expect(onRetryWithDiff.mock.calls[0]?.[0]?.id).toBe("b2");
  });

  it("Δ Timeline에서 Run 액션이 실행 콜백을 호출", () => {
    const onExecute = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onExecute={onExecute}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "Run" }));
    expect(onExecute).toHaveBeenCalledWith("npm test\r");
  });

  it("블록 액션 메뉴가 바깥 클릭으로 닫힘", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b4",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴 내부 포인터 다운은 바깥 클릭으로 처리되지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b4",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    const menuItem = screen.getByRole("menuitem", { name: /동시 복사/ });
    fireEvent.pointerDown(menuItem);
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Escape로 닫힘", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b5",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Tab으로 닫힘", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b7",
            command: "echo menu tab",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    const firstItem = screen.getByRole("menuitem", { name: /동시 복사/ });
    firstItem.focus();
    fireEvent.keyDown(firstItem, { key: "Tab" });
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴는 키보드로 탐색하고 Enter로 실행한다", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          {
            id: "b6",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    const menu = screen.getByRole("menu", { name: "블록 액션 메뉴" });
    const first = screen.getByRole("menuitem", { name: /동시 복사/ });
    const second = screen.getByRole("menuitem", { name: /블록 내 찾기/ });
    expect(first).toHaveFocus();
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    expect(second).toHaveFocus();
    fireEvent.keyDown(menu, { key: "Enter" });
    expect(writeText).toHaveBeenCalledTimes(0);
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Home/End로 첫/끝 항목으로 이동한다", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b8",
            command: "echo menu homeend",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    const menu = screen.getByRole("menu", { name: "블록 액션 메뉴" });
    const menuItems = screen.getAllByRole("menuitem");
    expect(menuItems.length).toBeGreaterThan(0);
    expect(menuItems[0]).toHaveFocus();

    fireEvent.keyDown(menu, { key: "End" });
    expect(menuItems[menuItems.length - 1]).toHaveFocus();

    fireEvent.keyDown(menu, { key: "Home" });
    expect(menuItems[0]).toHaveFocus();
  });

  it("블록 액션 메뉴는 화면 아래 공간이 부족하면 위로 펼쳐진다", () => {
    const viewportHeight = 190;
    Object.defineProperty(window, "innerHeight", { value: viewportHeight, configurable: true });
    const blocksData = [
      {
        id: "b6p",
        command: "echo menu test",
        output: "menu ok",
        exitCode: 0,
        startedAt: now - 1000,
        endedAt: now,
      },
    ];

    render(
      <WarpListView
        blocks={blocksData}
      />,
    );

    const menuButton = screen.getByRole("button", { name: "블록 액션" });
    vi.spyOn(menuButton, "getBoundingClientRect").mockReturnValue({
      x: 10,
      y: 140,
      top: 140,
      left: 10,
      right: 120,
      bottom: 160,
      width: 110,
      height: 20,
      toJSON: () => ({}),
    } as DOMRect);
    fireEvent.click(menuButton);

    const menu = screen.getByRole("menu", { name: "블록 액션 메뉴" });
    expect(menu.className).toContain("bottom-full");
    expect(menu.className).not.toContain("top-full");
  });

  it("블록 액션 메뉴는 화면 아래 공간이 충분하면 아래로 펼쳐진다", () => {
    const viewportHeight = 1200;
    Object.defineProperty(window, "innerHeight", { value: viewportHeight, configurable: true });
    render(
      <WarpListView
        blocks={[
          {
            id: "b6q",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    const menuButton = screen.getByRole("button", { name: "블록 액션" });
    vi.spyOn(menuButton, "getBoundingClientRect").mockReturnValue({
      x: 10,
      y: 40,
      top: 40,
      left: 10,
      right: 120,
      bottom: 60,
      width: 110,
      height: 20,
      toJSON: () => ({}),
    } as DOMRect);
    fireEvent.click(menuButton);

    const menu = screen.getByRole("menu", { name: "블록 액션 메뉴" });
    expect(menu.className).toContain("top-full");
    expect(menu.className).not.toContain("bottom-full");
  });

  it("블록 액션 메뉴는 메뉴 항목마다 단축키 정보를 갖는다", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b6k",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toHaveAttribute("aria-keyshortcuts", "Alt+C");
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toHaveAttribute("aria-label", "동시 복사 (Alt+C)");
    expect(screen.getByRole("menuitem", { name: /블록 내 찾기/ })).toHaveAttribute("aria-keyshortcuts", "Alt+F");
    expect(screen.getByRole("menuitem", { name: /블록 내 찾기/ })).toHaveAttribute("aria-label", "블록 내 찾기 (Alt+F)");
    expect(screen.getByRole("menuitem", { name: /스냅샷 공유/ })).toHaveAttribute("aria-keyshortcuts", "Alt+S");
    expect(screen.getByRole("menuitem", { name: /스냅샷 공유/ })).toHaveAttribute("aria-label", "스냅샷 공유 (Alt+S)");
  });

  it("블록 액션 메뉴는 Alt+C로 동시 복사를 실행한다", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          {
            id: "b6a",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "c", altKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Alt+F로 블록 내 검색을 연다", () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b6c",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /블록 내 찾기/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "f", altKey: true });
    expect(screen.queryByRole("menuitem", { name: /블록 내 찾기/ })).not.toBeInTheDocument();
    expect(screen.getByPlaceholderText("블록 내 검색")).toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Alt+S로 Snapshot을 클립보드에 복사한다", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          {
            id: "b6d",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    expect(screen.getByRole("menuitem", { name: /스냅샷 공유/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "s", altKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menuitem", { name: /스냅샷 공유/ })).not.toBeInTheDocument();
    expect(String(writeText.mock.calls[0]?.[0] ?? "")).toContain("```sh");
    expect(String(writeText.mock.calls[0]?.[0] ?? "")).toContain("menu ok");
  });

  it("블록 액션 메뉴는 Alt+R로 동시 복사를 실행한다", () => {
    const onRetryWithDiff = vi.fn();
    render(
      <WarpListView
        blocks={[
          {
            id: "b6e",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
        onRetryWithDiff={onRetryWithDiff}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "블록 액션" }));
    const retryMenuItem = screen.getByRole("menuitem", { name: /동시 복사/ });
    expect(retryMenuItem).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "r", altKey: true });
    expect(onRetryWithDiff).toHaveBeenCalledTimes(1);
    expect(onRetryWithDiff.mock.calls[0]?.[0]?.id).toBe("b6e");
    expect(screen.queryByRole("menuitem", { name: /동시 복사/ })).not.toBeInTheDocument();
  });

  it("블록 액션 메뉴는 Escape로 닫히면 트리거 버튼에 포커스를 돌려준다", async () => {
    render(
      <WarpListView
        blocks={[
          {
            id: "b6b",
            command: "echo menu test",
            output: "menu ok",
            exitCode: 0,
            startedAt: now - 1000,
            endedAt: now,
          },
        ]}
      />,
    );

    const trigger = screen.getByRole("button", { name: "블록 액션" });
    fireEvent.click(trigger);
    expect(screen.getByRole("menuitem", { name: /동시 복사/ })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("Cmd/Ctrl+Shift+C로 compared 필터 토글", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    expect(screen.getByText("표시 2")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "c", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("표시 1")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "c", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("표시 2")).toBeInTheDocument();
  });

  it("Cmd/Ctrl+Alt+Shift+C로 compared 필터 토글이 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    expect(screen.getByText("표시 2")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "c", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("표시 1")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "c", ctrlKey: true, altKey: true, shiftKey: true });
    expect(screen.getByText("표시 1")).toBeInTheDocument();
  });

  it("Cmd/Ctrl+Shift+Y로 Δ Timeline 토글", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.keyDown(window, { key: "y", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "y", ctrlKey: true, shiftKey: true });
    expect(screen.queryByText("최근 비교 히스토리")).not.toBeInTheDocument();
  });

  it("Cmd/Ctrl+Alt+Shift+Y로 Δ Timeline 토글이 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.keyDown(window, { key: "y", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "y", ctrlKey: true, altKey: true, shiftKey: true });
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
  });

  it("Cmd/Ctrl+Shift+Y로 닫을 때 타임라인 버튼으로 포커스 복귀", async () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    const timelineButton = screen.getByRole("button", { name: "Δ Timeline (1)" });
    fireEvent.keyDown(window, { key: "y", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "y", ctrlKey: true, shiftKey: true });
    await waitFor(() => {
      expect(screen.queryByText("최근 비교 히스토리")).not.toBeInTheDocument();
      expect(timelineButton).toHaveFocus();
    });
  });

  it("Δ Timeline이 열리면 검색창에 자동 포커스", async () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    const timelineButton = screen.getByRole("button", { name: "Δ Timeline (1)" });
    fireEvent.click(timelineButton);
    await waitFor(() => {
      expect(screen.getByPlaceholderText("타임라인 검색 (command/preview)")).toHaveFocus();
    });
  });

  it("Δ Timeline은 Escape로 닫히면 버튼에 포커스를 돌려준다", async () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    const timelineButton = screen.getByRole("button", { name: "Δ Timeline (1)" });
    fireEvent.click(timelineButton);
    await waitFor(() => {
      expect(screen.getByText("최근 비교 히스토리")).toBeInTheDocument();
    });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(timelineButton).toHaveFocus();
    });
  });

  it("Δ Timeline 검색으로 항목 필터링", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.change(screen.getByPlaceholderText("타임라인 검색 (command/preview)"), { target: { value: "lint" } });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline 검색창 ESC로 검색어 초기화", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(input, { target: { value: "lint" } });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    fireEvent.keyDown(input, { key: "Escape" });
    expect((input as HTMLInputElement).value).toBe("");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 검색창 포커스 단축키(Alt+F)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.keyDown(window, { key: "f", altKey: true });
    expect(document.activeElement).toBe(input);
  });

  it("Δ Timeline 검색창 포커스 단축키(Ctrl+F)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    expect(document.activeElement).toBe(input);
  });

  it("Δ Timeline 검색창 단축키(Ctrl+L)로 검색어 초기화", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(input, { target: { value: "lint" } });
    expect((input as HTMLInputElement).value).toBe("lint");
    fireEvent.keyDown(window, { key: "l", ctrlKey: true });
    expect((input as HTMLInputElement).value).toBe("");
  });

  it("Δ Timeline 검색창 단축키(Ctrl+L)로 포커스", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.keyDown(window, { key: "l", ctrlKey: true });
    expect(document.activeElement).toBe(input);
  });

  it("Δ Timeline 검색창 단축키는 Ctrl+Alt+L 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const input = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(input, { target: { value: "lint" } });
    expect((input as HTMLInputElement).value).toBe("lint");

    fireEvent.keyDown(window, { key: "l", ctrlKey: true, altKey: true });

    expect((input as HTMLInputElement).value).toBe("lint");
  });

  it("Δ Timeline 필터 리셋 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    fireEvent.click(screen.getByRole("button", { name: "고위험 1" }));
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "필터 리셋" }));
    expect((search as HTMLInputElement).value).toBe("");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 필터 리셋 단축키(Alt+R)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: "r", altKey: true });
    expect((search as HTMLInputElement).value).toBe("");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 필터 리셋 단축키(Ctrl+R)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: "r", ctrlKey: true });
    expect((search as HTMLInputElement).value).toBe("");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 필터 리셋 단축키는 Ctrl+Alt+R 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    expect((search as HTMLInputElement).value).toBe("rm -rf");

    fireEvent.keyDown(window, { key: "r", ctrlKey: true, altKey: true });

    expect((search as HTMLInputElement).value).toBe("rm -rf");
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline에서 Ctrl+Shift+R은 필터 리셋으로 처리하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "R", ctrlKey: true, shiftKey: true });

    expect((search as HTMLInputElement).value).toBe("rm -rf");
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline 상태 요약 배지 표시 및 개별 해제", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    const search = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    fireEvent.change(search, { target: { value: "rm -rf" } });
    fireEvent.click(screen.getByRole("button", { name: "고위험 1" }));
    fireEvent.click(screen.getByRole("button", { name: "정렬: 최근순" }));

    expect(screen.getByRole("button", { name: "상태 검색: rm -rf" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "상태 위험도: 고위험" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "상태 정렬: 변화량순" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "상태 위험도: 고위험" }));
    expect(screen.queryByRole("button", { name: "상태 위험도: 고위험" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "상태 검색: rm -rf" }));
    expect((search as HTMLInputElement).value).toBe("");
    expect(screen.getByText("$ npm test")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "상태 정렬: 변화량순" }));
    expect(screen.getByRole("button", { name: "정렬: 최근순" })).toBeInTheDocument();
  });

  it("Δ Timeline 리스크 배지 표시", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
          b4: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 2000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));
    expect(screen.getByText("HIGH")).toBeInTheDocument();
    expect(screen.getByText("MED")).toBeInTheDocument();
    expect(screen.getByText("LOW")).toBeInTheDocument();
  });

  it("Δ Timeline 리스크 필터 고위험", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
          b4: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 2000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));
    fireEvent.click(screen.getByRole("button", { name: "고위험 1" }));
    expect(screen.getByText("$ rm -rf ./dist")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm install")).not.toBeInTheDocument();
  });

  it("Δ Timeline 리스크 필터 단축키(Alt+1/2/3/0)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
          b4: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 2000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));

    fireEvent.keyDown(window, { key: "1", altKey: true });
    expect(screen.getByText("$ rm -rf ./dist")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm install")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "2", altKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "3", altKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm install")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "0", altKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.getByText("$ rm -rf ./dist")).toBeInTheDocument();
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
  });

  it("Δ Timeline 리스크 필터 단축키(Ctrl+1/2/3/0)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
          b4: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 2000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));

    fireEvent.keyDown(window, { key: "1", ctrlKey: true });
    expect(screen.getByText("$ rm -rf ./dist")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm install")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "3", ctrlKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm install")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "0", ctrlKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.getByText("$ rm -rf ./dist")).toBeInTheDocument();
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
  });

  it("Δ Timeline 리스크 필터에서 Ctrl/Alt 동시 눌림은 무시", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
          b4: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 2000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));

    fireEvent.keyDown(window, { key: "2", altKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "1", altKey: true, ctrlKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "3", altKey: true, ctrlKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "0", altKey: true, ctrlKey: true });
    expect(screen.getByText("$ npm install")).toBeInTheDocument();
    expect(screen.queryByText("$ rm -rf ./dist")).not.toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline 정렬 토글(최근순/변화량순) + Alt+S", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm install",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
          {
            id: "b4",
            command: "pnpm lint",
            output: "done",
            exitCode: 0,
            startedAt: now - 4000,
            endedAt: now - 3000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now,
          },
          b3: {
            added: 4,
            removed: 3,
            preview: "",
            addedLines: ["a"],
            removedLines: ["b"],
            comparedAt: now - 2000,
          },
          b4: {
            added: 2,
            removed: 0,
            preview: "",
            addedLines: ["a"],
            removedLines: [],
            comparedAt: now - 1000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (3)" }));
    const recentOrder = screen.getAllByRole("checkbox").map((el) => el.getAttribute("aria-label"));
    expect(recentOrder).toEqual(["npm test 선택", "pnpm lint 선택", "npm install 선택"]);

    fireEvent.click(screen.getByRole("button", { name: "정렬: 최근순" }));
    const deltaOrder = screen.getAllByRole("checkbox").map((el) => el.getAttribute("aria-label"));
    expect(deltaOrder).toEqual(["npm install 선택", "pnpm lint 선택", "npm test 선택"]);
    expect(screen.getByRole("button", { name: "정렬: 변화량순" })).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "s", altKey: true });
    expect(screen.getByRole("button", { name: "정렬: 최근순" })).toBeInTheDocument();
  });

  it("재시도+비교 큐 뱃지 표시", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    expect(screen.getByText("큐 3")).toBeInTheDocument();
  });

  it("재시도+비교 큐 상태/비우기 액션", () => {
    const onClearRetryCompareQueue = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={1}
        retryCompareInFlight
        onClearRetryCompareQueue={onClearRetryCompareQueue}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    expect(screen.getByText("실행 중 · 대기 1")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "큐 비우기" }));
    expect(onClearRetryCompareQueue).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 변경 되돌리기 버튼", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "큐 변경 되돌리기" }));
    expect(onUndoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 변경 되돌리기 단축키(Alt+Z)", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "z", altKey: true });
    expect(onUndoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 변경 되돌리기 단축키(Ctrl+Z)", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "z", ctrlKey: true });
    expect(onUndoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 변경 되돌리기 단축키는 Ctrl+Alt+Z에서 동작하지 않는다", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    const onRedoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        canRedoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        onRedoRetryCompareQueueChange={onRedoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "z", ctrlKey: true, altKey: true });
    expect(onUndoRetryCompareQueueChange).not.toHaveBeenCalled();
    expect(onRedoRetryCompareQueueChange).not.toHaveBeenCalled();
  });

  it("재시도+비교 큐 변경 다시실행 버튼", () => {
    const onRedoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canRedoRetryCompareQueueChange
        onRedoRetryCompareQueueChange={onRedoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "큐 변경 다시실행" }));
    expect(onRedoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 변경 다시실행 단축키(Alt+Shift+Z)", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    const onRedoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        canRedoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        onRedoRetryCompareQueueChange={onRedoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "Z", altKey: true, shiftKey: true });
    expect(onRedoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
    expect(onUndoRetryCompareQueueChange).toHaveBeenCalledTimes(0);
  });

  it("재시도+비교 큐 변경 다시실행 단축키(Ctrl+Shift+Z)", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    const onRedoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        canRedoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        onRedoRetryCompareQueueChange={onRedoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "Z", ctrlKey: true, shiftKey: true });
    expect(onRedoRetryCompareQueueChange).toHaveBeenCalledTimes(1);
    expect(onUndoRetryCompareQueueChange).toHaveBeenCalledTimes(0);
  });

  it("재시도+비교 큐 변경 다시실행 단축키는 Ctrl+Alt+Shift+Z에서 동작하지 않는다", () => {
    const onUndoRetryCompareQueueChange = vi.fn();
    const onRedoRetryCompareQueueChange = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        canUndoRetryCompareQueueChange
        canRedoRetryCompareQueueChange
        onUndoRetryCompareQueueChange={onUndoRetryCompareQueueChange}
        onRedoRetryCompareQueueChange={onRedoRetryCompareQueueChange}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "Z", ctrlKey: true, altKey: true, shiftKey: true });
    expect(onUndoRetryCompareQueueChange).not.toHaveBeenCalled();
    expect(onRedoRetryCompareQueueChange).not.toHaveBeenCalled();
  });

  it("재시도+비교 큐 일시정지/재개 토글", () => {
    const onToggleRetryCompareQueuePaused = vi.fn();
    const view = render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueuePaused={false}
        onToggleRetryCompareQueuePaused={onToggleRetryCompareQueuePaused}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "큐 일시정지" }));
    expect(onToggleRetryCompareQueuePaused).toHaveBeenCalledTimes(1);

    view.unmount();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueuePaused
        onToggleRetryCompareQueuePaused={onToggleRetryCompareQueuePaused}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    expect(screen.getByRole("button", { name: "큐 재개" })).toBeInTheDocument();
  });

  it("Δ Timeline 단축키 도움말 토글", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "단축키" }));
    expect(screen.getByText("타임라인 열기/닫기")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "단축키" }));
    expect(screen.queryByText("타임라인 열기/닫기")).not.toBeInTheDocument();
  });

  it("Δ Timeline 단축키 도움말 토글 단축키(Alt+/)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "/", altKey: true });
    expect(screen.getByText("타임라인 열기/닫기")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "/", altKey: true });
    expect(screen.queryByText("타임라인 열기/닫기")).not.toBeInTheDocument();
  });

  it("Δ Timeline 단축키 도움말 토글 단축키(Ctrl+/)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "/", ctrlKey: true });
    expect(screen.getByText("타임라인 열기/닫기")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "/", ctrlKey: true });
    expect(screen.queryByText("타임라인 열기/닫기")).not.toBeInTheDocument();
  });

  it("Δ Timeline 단축키 도움말 토글은 Slash 코드 경로(Ctrl+code=Slash)도 지원한다", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "Unidentified", code: "Slash", ctrlKey: true });
    expect(screen.getByText("타임라인 열기/닫기")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Unidentified", code: "Slash", ctrlKey: true });
    expect(screen.queryByText("타임라인 열기/닫기")).not.toBeInTheDocument();
  });

  it("재시도+비교 큐 일시정지 단축키(Alt+P)", () => {
    const onToggleRetryCompareQueuePaused = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        onToggleRetryCompareQueuePaused={onToggleRetryCompareQueuePaused}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "p", altKey: true });
    expect(onToggleRetryCompareQueuePaused).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 큐 일시정지 단축키는 Ctrl+Alt+P 조합에서 동작하지 않는다", () => {
    const onToggleRetryCompareQueuePaused = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        onToggleRetryCompareQueuePaused={onToggleRetryCompareQueuePaused}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "p", ctrlKey: true, altKey: true });
    expect(onToggleRetryCompareQueuePaused).toHaveBeenCalledTimes(0);
  });

  it("재시도+비교 큐 상세 목록/개별 제거", () => {
    const onRemoveRetryCompareQueueItem = vi.fn();
    const onPromoteRetryCompareQueueItem = vi.fn();
    const onDemoteRetryCompareQueueItem = vi.fn();
    const onMoveUpRetryCompareQueueItem = vi.fn();
    const onMoveDownRetryCompareQueueItem = vi.fn();
    const onPrioritizeRetryCompareQueueItem = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        retryCompareQueueWaiting={3}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
          { id: "q3", command: "npm run build" },
        ]}
        onPromoteRetryCompareQueueItem={onPromoteRetryCompareQueueItem}
        onDemoteRetryCompareQueueItem={onDemoteRetryCompareQueueItem}
        onMoveUpRetryCompareQueueItem={onMoveUpRetryCompareQueueItem}
        onMoveDownRetryCompareQueueItem={onMoveDownRetryCompareQueueItem}
        onPrioritizeRetryCompareQueueItem={onPrioritizeRetryCompareQueueItem}
        onRemoveRetryCompareQueueItem={onRemoveRetryCompareQueueItem}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    expect(screen.getByText("재시도+비교 큐")).toBeInTheDocument();
    expect(screen.getByText("pnpm lint")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "queue-promote-2" }));
    expect(onPromoteRetryCompareQueueItem).toHaveBeenCalledWith("q2");
    fireEvent.click(screen.getByRole("button", { name: "queue-next-2" }));
    expect(onPrioritizeRetryCompareQueueItem).toHaveBeenCalledWith("q2");
    fireEvent.click(screen.getByRole("button", { name: "queue-up-2" }));
    expect(onMoveUpRetryCompareQueueItem).toHaveBeenCalledWith("q2");
    fireEvent.click(screen.getByRole("button", { name: "queue-down-2" }));
    expect(onMoveDownRetryCompareQueueItem).toHaveBeenCalledWith("q2");
    fireEvent.click(screen.getByRole("button", { name: "queue-demote-2" }));
    expect(onDemoteRetryCompareQueueItem).toHaveBeenCalledWith("q2");
    fireEvent.click(screen.getByRole("button", { name: "queue-remove-2" }));
    expect(onRemoveRetryCompareQueueItem).toHaveBeenCalledWith("q2");
  });

  it("재시도+비교 큐 검색/지우기", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        retryCompareQueueWaiting={3}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
          { id: "q3", command: "npm run build" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.change(screen.getByPlaceholderText("큐 검색 (command)"), { target: { value: "lint" } });
    expect(screen.getByText("pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("npm run build")).not.toBeInTheDocument();
    expect(screen.getByText("표시 1/3")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "지우기" }));
    expect(screen.getByText("표시 3/3")).toBeInTheDocument();
  });

  it("재시도+비교 큐 검색 결과 필터 제거", () => {
    const onRemoveFilteredRetryCompareQueueItems = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        retryCompareQueueWaiting={3}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
          { id: "q3", command: "npm run build" },
        ]}
        onRemoveFilteredRetryCompareQueueItems={onRemoveFilteredRetryCompareQueueItems}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.change(screen.getByPlaceholderText("큐 검색 (command)"), { target: { value: "run build" } });
    fireEvent.click(screen.getByRole("button", { name: "필터 제거" }));
    expect(onRemoveFilteredRetryCompareQueueItems).toHaveBeenCalledTimes(1);
    expect(onRemoveFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q3"]);
  });

  it("재시도+비교 큐 검색 결과 필터 맨앞/맨뒤", () => {
    const onPromoteFilteredRetryCompareQueueItems = vi.fn();
    const onDemoteFilteredRetryCompareQueueItems = vi.fn();
    const onPrioritizeFilteredRetryCompareQueueItems = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        retryCompareQueueWaiting={3}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
          { id: "q3", command: "npm run build" },
        ]}
        onPrioritizeFilteredRetryCompareQueueItems={onPrioritizeFilteredRetryCompareQueueItems}
        onPromoteFilteredRetryCompareQueueItems={onPromoteFilteredRetryCompareQueueItems}
        onDemoteFilteredRetryCompareQueueItems={onDemoteFilteredRetryCompareQueueItems}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.change(screen.getByPlaceholderText("큐 검색 (command)"), { target: { value: "npm" } });
    fireEvent.click(screen.getByRole("button", { name: "필터 다음실행" }));
    expect(onPrioritizeFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q1", "q2", "q3"]);
    fireEvent.click(screen.getByRole("button", { name: "필터 맨앞" }));
    expect(onPromoteFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q1", "q2", "q3"]);
    fireEvent.click(screen.getByRole("button", { name: "필터 맨뒤" }));
    expect(onDemoteFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q1", "q2", "q3"]);
  });

  it("재시도+비교 큐 필터 액션 단축키", () => {
    const onPrioritizeFilteredRetryCompareQueueItems = vi.fn();
    const onPromoteFilteredRetryCompareQueueItems = vi.fn();
    const onDemoteFilteredRetryCompareQueueItems = vi.fn();
    const onRemoveFilteredRetryCompareQueueItems = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={3}
        retryCompareQueueWaiting={3}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
          { id: "q3", command: "npm run build" },
        ]}
        onPrioritizeFilteredRetryCompareQueueItems={onPrioritizeFilteredRetryCompareQueueItems}
        onPromoteFilteredRetryCompareQueueItems={onPromoteFilteredRetryCompareQueueItems}
        onDemoteFilteredRetryCompareQueueItems={onDemoteFilteredRetryCompareQueueItems}
        onRemoveFilteredRetryCompareQueueItems={onRemoveFilteredRetryCompareQueueItems}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.change(screen.getByPlaceholderText("큐 검색 (command)"), { target: { value: "run build" } });
    expect(screen.getByText("표시 1/3")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Enter", altKey: true, shiftKey: true });
    expect(onPrioritizeFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q3"]);

    fireEvent.keyDown(window, { key: "ArrowUp", altKey: true, shiftKey: true });
    expect(onPromoteFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q3"]);

    fireEvent.keyDown(window, { key: "ArrowDown", altKey: true, shiftKey: true });
    expect(onDemoteFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q3"]);

    fireEvent.keyDown(window, { key: "Delete", altKey: true });
    expect(onRemoveFilteredRetryCompareQueueItems).toHaveBeenCalledWith(["q3"]);
  });

  it("재시도+비교 큐 검색 포커스 단축키(Alt+Q)", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const input = screen.getByPlaceholderText("큐 검색 (command)");
    fireEvent.keyDown(window, { key: "q", altKey: true });
    expect(document.activeElement).toBe(input);
  });

  it("재시도+비교 큐 검색 포커스 단축키는 Ctrl+Alt+Q 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const queueInput = screen.getByPlaceholderText("큐 검색 (command)");
    const timelineInput = screen.getByPlaceholderText("타임라인 검색 (command/preview)");
    timelineInput.focus();
    expect(document.activeElement).toBe(timelineInput);

    fireEvent.keyDown(window, { key: "q", ctrlKey: true, altKey: true });

    expect(document.activeElement).toBe(timelineInput);
    expect(document.activeElement).not.toBe(queueInput);
  });

  it("재시도+비교 큐 검색창 ESC로 검색어 초기화", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    const input = screen.getByPlaceholderText("큐 검색 (command)");
    fireEvent.change(input, { target: { value: "lint" } });
    expect(screen.getByText("표시 1/2")).toBeInTheDocument();
    fireEvent.keyDown(input, { key: "Escape" });
    expect((input as HTMLInputElement).value).toBe("");
    expect(screen.getByText("표시 2/2")).toBeInTheDocument();
  });

  it("재시도+비교 큐 패널 접기/펼치기 버튼", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "접기" }));
    expect(screen.queryByPlaceholderText("큐 검색 (command)")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "펼치기" }));
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
  });

  it("재시도+비교 큐 패널 토글 단축키(Alt+K)", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "k", altKey: true });
    expect(screen.queryByPlaceholderText("큐 검색 (command)")).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: "k", altKey: true });
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
  });

  it("재시도+비교 큐 패널 토글 단축키는 Ctrl+Alt+K 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={2}
        retryCompareQueueWaiting={2}
        retryCompareQueueItems={[
          { id: "q1", command: "npm test" },
          { id: "q2", command: "pnpm lint" },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true, altKey: true });
    expect(screen.getByPlaceholderText("큐 검색 (command)")).toBeInTheDocument();
  });

  it("재시도+비교 현재 실행 커맨드 표시", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareQueueDepth={1}
        retryCompareQueueWaiting={0}
        retryCompareInFlight
        retryCompareCurrentCommand="npm test --watch=false"
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    expect(screen.getByText("npm test --watch=false")).toBeInTheDocument();
  });

  it("재시도+비교 완료 카운트 표시", () => {
    render(
      <WarpListView
        blocks={blocks}
        retryCompareCompletedCount={5}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    expect(screen.getByText("완료 5")).toBeInTheDocument();
  });

  it("재시도+비교 완료 카운트 리셋 액션", () => {
    const onResetRetryCompareCompletedCount = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareCompletedCount={5}
        onResetRetryCompareCompletedCount={onResetRetryCompareCompletedCount}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "완료 5" }));
    expect(onResetRetryCompareCompletedCount).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 완료 카운트 리셋 단축키(Alt+D)", () => {
    const onResetRetryCompareCompletedCount = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareCompletedCount={5}
        onResetRetryCompareCompletedCount={onResetRetryCompareCompletedCount}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "d", altKey: true });
    expect(onResetRetryCompareCompletedCount).toHaveBeenCalledTimes(1);
  });

  it("재시도+비교 완료 카운트 리셋 단축키는 Ctrl+Alt+D 조합에서 동작하지 않는다", () => {
    const onResetRetryCompareCompletedCount = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        retryCompareCompletedCount={5}
        onResetRetryCompareCompletedCount={onResetRetryCompareCompletedCount}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "d", ctrlKey: true, altKey: true });
    expect(onResetRetryCompareCompletedCount).toHaveBeenCalledTimes(0);
  });

  it("Δ Timeline 선택 후 선택 복사가 선택 항목만 복사", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "선택 복사" }));
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("pnpm lint");
    expect(copied).not.toContain("npm test");
  });

  it("Δ Timeline 선택 항목 복사 단축키(Alt+C)", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.keyDown(window, { key: "c", altKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("pnpm lint");
    expect(copied).not.toContain("npm test");
  });

  it("Δ Timeline 선택 항목 복사 단축키(Ctrl+C)", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.keyDown(window, { key: "c", ctrlKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("pnpm lint");
    expect(copied).not.toContain("npm test");
  });

  it("Δ Timeline 선택 항목 복사 단축키는 Ctrl+Alt+C 조합에서 동작하지 않는다", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.keyDown(window, { key: "c", ctrlKey: true, altKey: true });
    expect(writeText).toHaveBeenCalledTimes(0);
  });

  it("Δ Timeline 전체 복사 단축키(Alt+Shift+C)", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "C", altKey: true, shiftKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("pnpm lint");
    expect(copied).toContain("npm test");
  });

  it("Δ Timeline 전체 복사 단축키(Ctrl+Shift+C)", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "C", ctrlKey: true, shiftKey: true });
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = String(writeText.mock.calls[0]?.[0] ?? "");
    expect(copied).toContain("pnpm lint");
    expect(copied).toContain("npm test");
  });

  it("Δ Timeline 선택 재시도+비교가 선택 항목 전달", () => {
    const onRetrySelectedWithDiff = vi.fn();
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        onRetrySelectedWithDiff={onRetrySelectedWithDiff}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "선택 재시도+비교" }));
    expect(onRetrySelectedWithDiff).toHaveBeenCalledTimes(1);
    const payload = onRetrySelectedWithDiff.mock.calls[0]?.[0] ?? [];
    expect(Array.isArray(payload)).toBe(true);
    expect(payload).toHaveLength(1);
    expect(payload[0]?.id).toBe("b3");
  });

  it("Δ Timeline 선택 후 AI 선택요약이 선택 항목만 전달", () => {
    const onExplainAllDiffs = vi.fn();
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        onExplainAllDiffs={onExplainAllDiffs}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "AI 선택요약" }));
    expect(onExplainAllDiffs).toHaveBeenCalledTimes(1);
    const payload = String(onExplainAllDiffs.mock.calls[0]?.[0] ?? "");
    expect(payload).toContain("npm test");
    expect(payload).not.toContain("pnpm lint");
  });

  it("Δ Timeline 선택 반전 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    expect(screen.getByText("선택 1")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "선택 반전" }));
    expect(screen.getByText("선택 1")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(true);
  });

  it("Δ Timeline 선택 반전 단축키(Alt+I)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.keyDown(window, { key: "i", altKey: true });
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(true);
  });

  it("Δ Timeline 선택 반전 단축키는 Ctrl+Alt+I 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.keyDown(window, { key: "i", ctrlKey: true, altKey: true });
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 선택 전체 단축키(Alt+A)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "a", altKey: true });
    expect(screen.getByText("선택 2")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(true);
  });

  it("Δ Timeline 선택 전체 단축키(Ctrl+A)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "a", ctrlKey: true });
    expect(screen.getByText("선택 2")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(true);
  });

  it("Δ Timeline 선택 전체 단축키는 Ctrl+Alt+A 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "a", ctrlKey: true, altKey: true });
    expect(screen.getByText("선택 0")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 선택 해제 단축키(Alt+Shift+A)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "a", altKey: true });
    expect(screen.getByText("선택 2")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "A", altKey: true, shiftKey: true });
    expect(screen.getByText("선택 0")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 선택 해제 단축키(Ctrl+Shift+A)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "a", ctrlKey: true });
    expect(screen.getByText("선택 2")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "A", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("선택 0")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByRole("checkbox", { name: "pnpm lint 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 고위험 선택 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("button", { name: "고위험 선택" }));
    expect(screen.getByText("선택 1")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "rm -rf ./dist 선택" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 고위험 선택 단축키(Alt+H)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "rm -rf ./dist",
            output: "done",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "dangerous remove",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "h", altKey: true });
    expect(screen.getByText("선택 1")).toBeInTheDocument();
    expect((screen.getByRole("checkbox", { name: "rm -rf ./dist 선택" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: "npm test 선택" }) as HTMLInputElement).checked).toBe(false);
  });

  it("Δ Timeline 선택만 보기 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "선택만" }));
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "선택만" }));
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 선택만 보기 단축키(Alt+O)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    expect(screen.getByText("선택 1")).toBeInTheDocument();
    fireEvent.keyDown(document, { key: "o", code: "KeyO", altKey: true });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 점프/이전/다음 탐색", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));

    fireEvent.click(screen.getByRole("button", { name: "선택 점프" }));
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "다음 선택" }));
    expect(screen.getByText("재시도+비교 · +2 / -0")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "이전 선택" }));
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 단축키 탐색(Alt+Enter/↑/↓)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));

    fireEvent.keyDown(window, { key: "Enter", altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowDown", altKey: true });
    expect(screen.getByText("재시도+비교 · +2 / -0")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowUp", altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 단축키 탐색(Ctrl+Enter/Ctrl+Shift+Enter)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));

    fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
    expect(screen.getByText("재시도+비교 · +2 / -0")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Enter", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 탐색은 Ctrl+Alt+Enter 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));

    fireEvent.keyDown(window, { key: "Enter", ctrlKey: true, altKey: true });
    expect(screen.queryByText("재시도+비교 · +1 / -1")).not.toBeInTheDocument();
    expect(screen.queryByText("재시도+비교 · +2 / -0")).not.toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 탐색은 Ctrl+Alt+↑/↓ 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));

    fireEvent.keyDown(window, { key: "Enter", altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowDown", ctrlKey: true, altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowUp", ctrlKey: true, altKey: true });
    expect(screen.getByText("재시도+비교 · +1 / -1")).toBeInTheDocument();
  });

  it("Δ Timeline에서 선택 항목 핀/핀해제", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    expect(screen.getByText("PIN")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "핀 해제" }));
    expect(screen.queryByText("PIN")).not.toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 핀/핀해제 단축키(Alt+J/Alt+Shift+J)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));

    fireEvent.keyDown(window, { key: "j", altKey: true });
    expect(screen.getByText("PIN")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "J", altKey: true, shiftKey: true });
    expect(screen.queryByText("PIN")).not.toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 핀 단축키(Ctrl+J)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    expect(screen.getByText("PIN")).toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 핀 단축키는 Ctrl+Alt+J 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.keyDown(window, { key: "j", ctrlKey: true, altKey: true });
    expect(screen.queryByText("PIN")).not.toBeInTheDocument();
  });

  it("Δ Timeline 선택 항목 핀해제 단축키(Ctrl+Shift+J)", () => {
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "npm test 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    expect(screen.getByText("PIN")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "J", ctrlKey: true, shiftKey: true });
    expect(screen.queryByText("PIN")).not.toBeInTheDocument();
  });

  it("Δ Timeline 핀만 보기 필터", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀만" }));
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
  });

  it("Δ Timeline 핀만 보기 단축키(Alt+M)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));

    fireEvent.keyDown(window, { key: "m", altKey: true });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "m", altKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 핀만 보기 단축키(Ctrl+M)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));

    fireEvent.keyDown(window, { key: "m", ctrlKey: true });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "m", ctrlKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 핀만 보기 단축키는 Ctrl+Alt+M 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));

    fireEvent.keyDown(window, { key: "m", ctrlKey: true, altKey: true });
    expect(screen.getByText("$ pnpm lint")).toBeInTheDocument();
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
  });

  it("Δ Timeline 필터 핀/핀해제 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("button", { name: "필터 핀" }));
    expect(screen.getAllByText("PIN")).toHaveLength(2);

    fireEvent.click(screen.getByRole("button", { name: "필터 핀해제" }));
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 필터 핀 단축키(Alt+Shift+P)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "P", altKey: true, shiftKey: true });
    expect(screen.getAllByText("PIN")).toHaveLength(2);
  });

  it("Δ Timeline 필터 핀 단축키(Ctrl+Shift+P)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "P", ctrlKey: true, shiftKey: true });
    expect(screen.getAllByText("PIN")).toHaveLength(2);
  });

  it("Δ Timeline 필터 핀 단축키는 Ctrl+Alt+Shift+P 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.keyDown(window, { key: "P", ctrlKey: true, altKey: true, shiftKey: true });
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 필터 핀해제 단축키(Alt+Shift+O)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("button", { name: "필터 핀" }));
    expect(screen.getAllByText("PIN")).toHaveLength(2);

    fireEvent.keyDown(window, { key: "O", altKey: true, shiftKey: true });
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 필터 핀해제 단축키(Ctrl+Shift+O)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("button", { name: "필터 핀" }));
    expect(screen.getAllByText("PIN")).toHaveLength(2);

    fireEvent.keyDown(window, { key: "O", ctrlKey: true, shiftKey: true });
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 핀 전체 해제 버튼", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀만" }));
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "핀 전체 해제" }));
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 핀 전체 해제 단축키(Alt+Shift+U)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀만" }));
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "u", altKey: true, shiftKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 핀 전체 해제 단축키(Ctrl+Shift+U)", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀만" }));
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "U", ctrlKey: true, shiftKey: true });
    expect(screen.getByText("$ npm test")).toBeInTheDocument();
    expect(screen.queryAllByText("PIN")).toHaveLength(0);
  });

  it("Δ Timeline 핀 전체 해제 단축키는 Ctrl+Alt+Shift+U 조합에서 동작하지 않는다", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "pnpm lint",
            output: "ok",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "lint fixed",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 3000,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (2)" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "pnpm lint 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀 선택" }));
    fireEvent.click(screen.getByRole("button", { name: "핀만" }));
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "U", ctrlKey: true, altKey: true, shiftKey: true });
    expect(screen.queryByText("$ npm test")).not.toBeInTheDocument();
    expect(screen.queryAllByText("PIN")).toHaveLength(1);
  });

  it("Δ Timeline에서 전체 복사로 전체 diff를 복사", () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(
      <WarpListView
        blocks={blocks}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "전체 복사" }));
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(String(writeText.mock.calls[0]?.[0] ?? "")).toContain("## 1. npm test");
  });

  it("Δ Timeline AI 요약이 상위 콜백 호출", () => {
    const onExplainAllDiffs = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onExplainAllDiffs={onExplainAllDiffs}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "AI 요약" }));
    expect(onExplainAllDiffs).toHaveBeenCalledTimes(1);
    expect(String(onExplainAllDiffs.mock.calls[0]?.[0] ?? "")).toContain("command: npm test");
  });

  it("Δ Timeline 비교 초기화가 상위 콜백 호출", () => {
    const onClearCompareResults = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onClearCompareResults={onClearCompareResults}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.click(screen.getByRole("button", { name: "비교 초기화" }));
    expect(onClearCompareResults).toHaveBeenCalledTimes(1);
  });

  it("Δ Timeline 비교 초기화 단축키(Ctrl+K)", () => {
    const onClearCompareResults = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onClearCompareResults={onClearCompareResults}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(onClearCompareResults).toHaveBeenCalledTimes(1);
  });

  it("Δ Timeline 비교 초기화 단축키는 Ctrl+Alt+K 조합에서 동작하지 않는다", () => {
    const onClearCompareResults = vi.fn();
    render(
      <WarpListView
        blocks={blocks}
        onClearCompareResults={onClearCompareResults}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "test changed",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
        }}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Δ Timeline (1)" }));
    fireEvent.keyDown(window, { key: "k", ctrlKey: true, altKey: true });
    expect(onClearCompareResults).not.toHaveBeenCalled();
  });

  it("비교 누적 요약 Σ +N/-M 표시", () => {
    render(
      <WarpListView
        blocks={[
          ...blocks,
          {
            id: "b3",
            command: "npm run build",
            output: "another",
            exitCode: 0,
            startedAt: now - 2000,
            endedAt: now - 1000,
          },
        ]}
        compareResultByBlock={{
          b2: {
            added: 1,
            removed: 1,
            preview: "",
            addedLines: ["new line"],
            removedLines: ["old line"],
            comparedAt: now,
          },
          b3: {
            added: 2,
            removed: 0,
            preview: "",
            addedLines: ["a", "b"],
            removedLines: [],
            comparedAt: now - 5000,
          },
        }}
      />,
    );
    expect(screen.getByText("Σ +3/-1")).toBeInTheDocument();
  });
});
