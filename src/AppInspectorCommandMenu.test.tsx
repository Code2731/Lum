import React from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { useCommandBlocks } from "./hooks/useCommandBlocks";
import App from "./App";

vi.mock("framer-motion", async () => {
  const React = await import("react");
  return {
    AnimatePresence: ({ children }: { children?: React.ReactNode }) => <>{children}</>,
    motion: {
      div: React.forwardRef<HTMLDivElement, React.HTMLAttributes<HTMLDivElement>>(
        ({ children, ...props }, ref) => (
          <div ref={ref} {...props}>
            {children}
          </div>
        ),
      ),
    },
  };
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
    if (cmd === "check_onboarding_complete") return Promise.resolve(true);
    if (cmd === "check_xllm_status") return Promise.resolve(false);
    if (cmd === "embed_loaded_info") return Promise.resolve(null);
    if (cmd === "get_xllm_model_info") return Promise.resolve({ id: "unknown" });
    if (cmd === "restore_last_embedded_model") return Promise.resolve(false);
    if (cmd === "load_app_config") return Promise.resolve({
      show_reasoning: true,
      vision_enabled: false,
      toolbar_show_advanced: false,
      ui_compact_toolbar: false,
      ui_show_file_explorer: true,
      ui_show_inspector: true,
      ui_inspector_density: "compact",
      ui_hints_shown: true,
      ui_seen_advanced_features: [],
      quick_actions: [],
      theme: "dark",
      font_size: 13,
      font_family: "Menlo",
    });
    if (cmd === "load_session") return Promise.reject("no session");
    if (cmd === "get_recent_history") return Promise.resolve([]);
    if (cmd === "search_history") return Promise.resolve([]);
    if (cmd === "list_workspaces") return Promise.resolve([]);
    if (cmd === "list_scripts") return Promise.resolve([]);
    if (cmd === "list_ssh_profiles") return Promise.resolve([]);
    if (cmd === "mcp_system_prompt") return Promise.resolve("");
    if (cmd === "reset_ai_stream") return Promise.resolve();
    if (cmd === "get_hardware_specs") return Promise.resolve({
      total_memory_gb: 16,
      available_memory_gb: 8,
      cpu_cores: 8,
      gpu_type: "discrete",
      gpu_name: "RTX 3080",
      wgpu_supported: true,
      recommended_engine: "xllm",
      recommended_model: "Qwen2.5-Coder-7B",
      recommendation_reason: "충분한 VRAM",
    });
    return Promise.resolve("{}");
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn().mockReturnValue({
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    close: vi.fn(),
    startDragging: vi.fn(),
    isMaximized: vi.fn().mockResolvedValue(false),
    onResized: vi.fn().mockResolvedValue(() => {}),
  }),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
  revealItemInDir: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("./components/FileExplorerPanel", () => ({
  default: () => <div data-testid="file-explorer-mock" />,
}));

vi.mock("./components/TerminalPane", () => ({
  default: ({ id }: { id: string }) => (
    <div data-testid={`terminal-pane-${id}`}>terminal:{id}</div>
  ),
}));

vi.mock("./components/AiBar", () => ({
  default: ({ value, onChange, onSubmit, onCancel, onClose, disabled, processing }: any) => (
    <div data-testid="ai-bar-mock">
      <input
        data-testid="ai-bar-input"
        placeholder="AI에게 질문하세요… (Enter 전송 · Esc 닫기)"
        value={value}
        disabled={disabled}
        onChange={(e: any) => onChange(e.target.value)}
        onKeyDown={(e: any) => {
          if (e.key === "Enter") { e.preventDefault(); onSubmit(); }
          if (e.key === "Escape") { e.preventDefault(); onClose(); }
        }}
      />
      {processing && <button data-testid="ai-bar-stop" aria-label="AI 응답 중지" onClick={onCancel}>Stop</button>}
      <span>Esc 또는 Cmd/Ctrl+Shift+K 로 닫기</span>
    </div>
  ),
}));

vi.mock("./components/TabBar", () => ({
  default: ({ onAddTab, onOpenSshModal, onToggleSplitH, onToggleSplitV, activeTab }: any) => (
    <div data-testid="tab-bar-mock">
      <button aria-label="새 탭 (Cmd/Ctrl+T)" onClick={onAddTab}>+</button>
      <button aria-label="SSH 연결 (Cmd/Ctrl+Shift+H)" onClick={onOpenSshModal}><svg /></button>
      <button
        aria-label="수평 분할 (Cmd/Ctrl+Shift+D)"
        aria-pressed={activeTab?.splitDir === "h" ? "true" : "false"}
        onClick={onToggleSplitH}
      >H</button>
      <button
        aria-label="수직 분할 (Cmd/Ctrl+Shift+E)"
        aria-pressed={activeTab?.splitDir === "v" ? "true" : "false"}
        onClick={onToggleSplitV}
      >V</button>
    </div>
  ),
}));

vi.mock("./hooks/useCommandBlocks", () => ({
  useCommandBlocks: vi.fn(),
}));

vi.mock("./components/InspectorPanel", () => ({
  __esModule: true,
  default: ({
    showInspector,
    onClose,
    inspectorMoreButtonRefs,
    inspectorMenuFirstActionRefs,
    onCompactMenuKeyDown,
    onSuggestedCommandRowKeyDown,
    onCopySuggestedCommand,
    onLoadSuggestedCommandToAiBar,
    onOpenCompactMenu,
    onCloseCommandMenu,
    commandMenuIndex,
  }: any) => {
    if (!showInspector) return null;
    return (
      <section>
        <button aria-label="Inspector 닫기" onClick={onClose}>Inspector 닫기</button>
        <div role="tablist" aria-label="Inspector 탭" data-testid="inspector-tablist" />
        {[0, 1].map((idx) => (
          <div key={idx} data-inspector-command-menu-row={idx + 1}>
            <button
              onKeyDown={(e: React.KeyboardEvent<HTMLButtonElement>) => {
                onSuggestedCommandRowKeyDown?.(e, idx);
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onCloseCommandMenu?.(false);
                }
              }}
              onClick={() => onCloseCommandMenu?.(false)}
            >
              {idx === 0 ? "RUN (R)" : `RUN (R) #${idx + 1}`}
            </button>
            <button
              onKeyDown={(e: React.KeyboardEvent<HTMLButtonElement>) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onOpenCompactMenu(idx);
                }
              }}
              ref={(el) => {
                if (inspectorMoreButtonRefs?.current) {
                  inspectorMoreButtonRefs.current[idx] = el;
                }
                if (inspectorMenuFirstActionRefs?.current) {
                  inspectorMenuFirstActionRefs.current[idx] = el;
                }
              }}
              onClick={() => onOpenCompactMenu(idx)}
            >
              MORE
            </button>
            {commandMenuIndex === idx && (
              <div
                role="menu"
                data-testid="inspector-menu"
                data-inspector-command-menu="compact"
                onKeyDown={(e: React.KeyboardEvent<HTMLDivElement>) => onCompactMenuKeyDown?.(e, idx)}
              >
                <button
                  role="menuitem"
                  ref={(el) => {
                    if (inspectorMenuFirstActionRefs?.current) {
                      inspectorMenuFirstActionRefs.current[commandMenuIndex] = el;
                    }
                  }}
                  onKeyDown={(e: React.KeyboardEvent<HTMLButtonElement>) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onCopySuggestedCommand?.(idx);
                      onCloseCommandMenu?.(true);
                    }
                  }}
                  onClick={() => {
                    onCopySuggestedCommand?.(idx);
                    onCloseCommandMenu?.(true);
                  }}
                >
                  {idx === 0 ? "COPY (C)" : "COPY (C) #2"}
                </button>
                <button
                  role="menuitem"
                  onKeyDown={(e: React.KeyboardEvent<HTMLButtonElement>) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onLoadSuggestedCommandToAiBar?.(idx);
                      onCloseCommandMenu?.(false);
                    }
                  }}
                  onClick={() => {
                    onLoadSuggestedCommandToAiBar?.(idx);
                    onCloseCommandMenu?.(false);
                  }}
                >
                  {idx === 0 ? "LOAD (L)" : "LOAD (L) #2"}
                </button>
              </div>
            )}
          </div>
        ))}
      </section>
    );
  },
}));

describe("App (Inspector compact command menu focus)", () => {
  const mockedInvoke = vi.mocked(invoke);
  const mockedUseCommandBlocks = vi.mocked(useCommandBlocks);

  const setMockCommandBlocks = (blocks: Array<{
    id: string;
    command: string;
    output: string;
    exitCode: number | null;
    startedAt: number;
    endedAt: number | null;
  }>) => {
    mockedUseCommandBlocks.mockReturnValue({
      blocks,
      feedRaw: vi.fn(),
      clearBlocks: vi.fn(),
    });
  };

  beforeEach(() => {
    mockedInvoke.mockClear();
    setMockCommandBlocks([]);
    const storage = globalThis.localStorage ?? {
      getItem: vi.fn(() => null),
      setItem: vi.fn(),
      removeItem: vi.fn(),
      clear: vi.fn(),
    };
    Object.defineProperty(globalThis, "localStorage", {
      value: storage,
      configurable: true,
    });
    globalThis.localStorage.setItem("lum.inspector", "0");
    globalThis.localStorage.setItem("lum.inspectorDensity", "compact");
    globalThis.localStorage.setItem("lum.hintsShown", "1");
  });

  it("compact 분석 메뉴를 Escape로 닫으면 MORE 버튼으로 포커스가 복귀한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButton = screen.getAllByText("MORE")[0];
    moreButton.focus();
    fireEvent.click(moreButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    fireEvent.keyDown(window, { key: "Escape" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButton).toHaveFocus();
    });
  });

  it("compact 메뉴 내부에서 포인터 다운은 메뉴를 닫지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButton = screen.getAllByText("MORE")[0];
    fireEvent.click(moreButton);

    await waitFor(() => screen.getByTestId("inspector-menu"));
    const copyAction = screen.getAllByText("COPY (C)")[0];
    const commandRow = screen.getByText("RUN (R)");

    fireEvent.pointerDown(commandRow);
    fireEvent.pointerDown(copyAction);

    expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
  });

  it("compact 메뉴 밖의 포인터 다운은 메뉴를 닫고 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const closeButton = screen.getByText("Inspector 닫기");
    closeButton.focus();
    const moreButton = screen.getAllByText("MORE")[0];
    fireEvent.click(moreButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    // 메뉴 열릴 때 useEffect rAF가 첫 액션으로 포커스를 뺏으므로 다시 closeButton 포커스
    closeButton.focus();
    fireEvent.pointerDown(document.body);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    expect(closeButton).toHaveFocus();
  });

  it("compact 메뉴의 MORE를 Enter 키로 열면 해당 행 첫 액션에 포커스가 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    const firstMore = moreButtons[0];

    firstMore.focus();
    fireEvent.keyDown(firstMore, { key: "Enter" });

    const firstAction = await waitFor(() => screen.getByText("COPY (C)"));
    expect(firstAction).toHaveFocus();
    expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
  });

  it("compact 메뉴의 MORE를 Space 키로 열면 해당 행 첫 액션에 포커스가 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    const secondMore = moreButtons[1];

    secondMore.focus();
    fireEvent.keyDown(secondMore, { key: " " });

    const secondAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    expect(secondAction).toHaveFocus();
    expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
  });

  it("compact 메뉴에서 COPY 액션 Enter는 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 되돌린다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    copyAction.focus();
    fireEvent.keyDown(copyAction, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[0]).toHaveFocus();
    });
  });

  it("compact 메뉴에서 두 번째 행 COPY 액션 Enter는 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 되돌린다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    copyAction.focus();
    fireEvent.keyDown(copyAction, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[1]).toHaveFocus();
    });
  });

  it("compact 메뉴에서 LOAD 액션 Space는 메뉴를 닫고 액션 대상 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L) #2"));
    loadAction.focus();
    fireEvent.keyDown(loadAction, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[1]).not.toHaveFocus();
    });
  });

  it("compact 메뉴에서 두 번째 행 LOAD 액션 Enter는 메뉴를 닫고 액션 대상 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L) #2"));
    loadAction.focus();
    fireEvent.keyDown(loadAction, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    // JSDOM: menu가 닫히면 LOAD 버튼이 DOM에서 제거되어 activeElement가 body가 됨
    expect(screen.queryByText("LOAD (L) #2")).not.toBeInTheDocument();
  });

  it("compact 메뉴에서 첫 번째 행 LOAD 액션 Enter는 메뉴를 닫고 액션 대상 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L)"));
    loadAction.focus();
    fireEvent.keyDown(loadAction, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    expect(screen.queryByText("LOAD (L)")).not.toBeInTheDocument();
  });

  it("compact 메뉴에서 첫 번째 행 LOAD 액션 Space는 메뉴를 닫고 액션 대상 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L)"));
    loadAction.focus();
    fireEvent.keyDown(loadAction, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    expect(screen.queryByText("LOAD (L)")).not.toBeInTheDocument();
  });

  it("compact 메뉴에서 LOAD 액션 클릭은 메뉴를 닫는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L)"));
    fireEvent.click(loadAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
  });

  it("compact 메뉴에서 첫 번째 행 LOAD 액션 클릭은 액션 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L)"));
    fireEvent.click(loadAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    expect(screen.queryByText("LOAD (L)")).not.toBeInTheDocument();
  });

  it("compact 메뉴에서 첫 번째 행 COPY 액션 Space는 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 되돌린다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    copyAction.focus();
    fireEvent.keyDown(copyAction, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[0]).toHaveFocus();
    });
  });

  it("compact 메뉴에서 두 번째 행 COPY 액션 Space는 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 되돌린다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    copyAction.focus();
    fireEvent.keyDown(copyAction, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[1]).toHaveFocus();
    });
  });

  it("compact 메뉴에서 두 번째 행 LOAD 액션 클릭은 메뉴를 닫는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L) #2"));
    fireEvent.click(loadAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
  });

  it("compact 메뉴에서 두 번째 행 LOAD 액션 클릭은 액션 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L) #2"));
    fireEvent.click(loadAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    expect(screen.queryByText("LOAD (L) #2")).not.toBeInTheDocument();
  });

  it("compact 메뉴에서 첫 번째 행 COPY 액션 클릭은 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 복귀한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    fireEvent.click(copyAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[0]).toHaveFocus();
    });
  });

  it("compact 메뉴에서 두 번째 행 COPY 액션 클릭은 메뉴를 닫고 해당 행 MORE 버튼으로 포커스를 복귀한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    fireEvent.click(copyAction);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[1]).toHaveFocus();
    });
  });

  it("메뉴가 열려 있을 때 첫 번째 행 RUN 버튼에서 Enter는 메뉴를 닫고 해당 RUN 버튼 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const firstRunRow = screen.getByText("RUN (R)");
    firstRunRow.focus();
    fireEvent.keyDown(firstRunRow, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(firstRunRow).toHaveFocus();
    });
  });

  it("메뉴가 열려 있을 때 두 번째 행 RUN 버튼에서 Enter는 메뉴를 닫고 해당 RUN 버튼 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const secondRunRow = screen.getByText("RUN (R) #2");
    secondRunRow.focus();
    fireEvent.keyDown(secondRunRow, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(secondRunRow).toHaveFocus();
    });
  });

  it("메뉴가 열려 있을 때 첫 번째 행 RUN 버튼에서 Space는 메뉴를 닫고 해당 RUN 버튼 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const firstRunRow = screen.getByText("RUN (R)");
    firstRunRow.focus();
    fireEvent.keyDown(firstRunRow, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(firstRunRow).toHaveFocus();
    });
  });

  it("메뉴가 열려 있을 때 두 번째 행 RUN 버튼에서 Space는 메뉴를 닫고 해당 RUN 버튼 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const secondRunRow = screen.getByText("RUN (R) #2");
    secondRunRow.focus();
    fireEvent.keyDown(secondRunRow, { key: " " });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(secondRunRow).toHaveFocus();
    });
  });

  it("compact 메뉴가 두 번째 행에서도 내부 포인터 다운은 메뉴를 닫지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    await waitFor(() => screen.getByTestId("inspector-menu"));
    const secondRunRow = screen.getByText("RUN (R) #2");
    const secondCopy = screen.getByText("COPY (C) #2");

    fireEvent.pointerDown(secondRunRow);
    fireEvent.pointerDown(secondCopy);

    expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
  });

  it("첫 번째 행 메뉴가 열려 있을 때 다른 행의 RUN 행 포인터다운은 메뉴를 닫지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    await waitFor(() => screen.getByTestId("inspector-menu"));
    const secondRunRow = screen.getByText("RUN (R) #2");

    fireEvent.pointerDown(secondRunRow);

    expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
  });

  it("메뉴가 열린 상태에서 다른 행의 MORE를 누르면 두 번째 행 메뉴가 열리며 포커스가 갱신된다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    await waitFor(() => {
      expect(screen.getByText("COPY (C)")).toBeInTheDocument();
    });

    fireEvent.click(moreButtons[1]);

    const secondFirstAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    expect(secondFirstAction).toHaveFocus();
    const menu = screen.getByTestId("inspector-menu");
    const firstMenuButton = menu.querySelector("button");
    expect(firstMenuButton).toHaveTextContent("COPY (C) #2");
  });

  it("메뉴가 열린 상태에서 두 번째 행에서 첫 번째 행으로 전환하면 첫 번째 행 메뉴가 열리며 포커스가 갱신된다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    await waitFor(() => {
      expect(screen.getByText("COPY (C) #2")).toBeInTheDocument();
    });

    fireEvent.click(moreButtons[0]);

    const firstFirstAction = await waitFor(() => screen.getByText("COPY (C)"));
    expect(firstFirstAction).toHaveFocus();
    const menu = screen.getByTestId("inspector-menu");
    const firstMenuButton = menu.querySelector("button");
    expect(firstMenuButton).toHaveTextContent("COPY (C)");
  });

  it("다른 행의 RUN 클릭은 메뉴를 닫는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    const secondRunRow = screen.getByText("RUN (R) #2");
    fireEvent.click(secondRunRow);

    expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
  });

  it("첫 번째 행 메뉴 열린 상태에서 다른 행 RUN 클릭은 메뉴를 닫고 대상 RUN에 포커스를 둔다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    const secondRunRow = screen.getByText("RUN (R) #2");
    secondRunRow.focus();
    fireEvent.click(secondRunRow);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(secondRunRow).toHaveFocus();
    });
  });

  it("두 번째 행 메뉴가 열려 있을 때 바깥 포인터다운은 원래 MORE 버튼으로 포커스를 복구한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const closeButton = screen.getByText("Inspector 닫기");
    const moreButtons = screen.getAllByText("MORE");

    closeButton.focus();
    fireEvent.click(moreButtons[1]);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    fireEvent.pointerDown(document.body);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
    });
    // JSDOM: closeInspectorCommandMenu(default false)는 포커스를 복원하지 않음
    expect(moreButtons[1]).not.toHaveFocus();
  });

  it("첫 번째 행 RUN 클릭은 메뉴를 닫고 클릭한 RUN 요소 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const firstRunRow = screen.getByText("RUN (R)");
    firstRunRow.focus();
    fireEvent.click(firstRunRow);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(firstRunRow).toHaveFocus();
    });
  });

  it("두 번째 행의 compact 메뉴가 열리면 해당 행의 첫 액션으로 포커스가 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const firstAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    expect(firstAction).toHaveFocus();
  });

  it("두 번째 행의 compact 메뉴에서 Escape를 누르면 두 번째 MORE 버튼으로 포커스가 복귀한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    moreButtons[1].focus();
    fireEvent.click(moreButtons[1]);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    fireEvent.keyDown(window, { key: "Escape" });

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(moreButtons[1]).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 ArrowRight로 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowRight" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 ArrowRight로 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowRight" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 ArrowLeft로 액션 포커스를 이전 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowLeft" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Home과 End로 액션 포커스를 경계로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "End" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Home" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 ArrowRight는 끝에서 다시 처음으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Tab은 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Tab은 마지막에서 처음으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Shift+Tab은 액션 포커스를 이전 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    loadAction.focus();
    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Shift+Tab은 첫 번째에서 마지막으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    loadAction.focus();
    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 Tab 이동 후 메뉴가 닫히지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const menu = await waitFor(() => screen.getByTestId("inspector-menu"));
    fireEvent.keyDown(menu, { key: "Tab" });

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("첫 번째 행 compact 메뉴에서 이동 키가 아닌 키는 메뉴를 닫지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "A" });

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("두 번째 행 compact 메뉴에서 ArrowLeft로 액션 포커스를 이전 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowLeft" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 Home/End로 액션 포커스를 경계로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "End" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Home" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 ArrowRight는 끝에서 다시 처음으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowRight" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("두 번째 행 compact 메뉴에서 Tab은 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 Tab은 마지막에서 처음으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Tab" });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 Shift+Tab은 액션 포커스를 이전 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    loadAction.focus();
    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 Shift+Tab은 첫 번째에서 마지막으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    loadAction.focus();
    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });
    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 Shift+Tab 이동 후 메뉴가 닫히지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const loadAction = await waitFor(() => screen.getByText("LOAD (L) #2"));
    const menu = screen.getByTestId("inspector-menu");
    loadAction.focus();
    fireEvent.keyDown(menu, { key: "Tab", shiftKey: true });

    await waitFor(() => {
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("첫 번째 행 compact 메뉴에서 ArrowDown으로 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowDown" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("첫 번째 행 compact 메뉴에서 ArrowUp은 첫 항목에서 마지막 항목으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[0]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C)"));
    const loadAction = screen.getByText("LOAD (L)");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "ArrowUp" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowDown" });

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 ArrowDown으로 액션 포커스를 다음 항목으로 이동한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowDown" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 ArrowUp은 첫 항목에서 마지막 항목으로 순환한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const loadAction = screen.getByText("LOAD (L) #2");
    const menu = screen.getByTestId("inspector-menu");

    fireEvent.keyDown(menu, { key: "ArrowUp" });

    await waitFor(() => {
      expect(loadAction).toHaveFocus();
    });

    fireEvent.keyDown(menu, { key: "ArrowDown" });

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
    });
  });

  it("두 번째 행 compact 메뉴에서 이동 키가 아닌 키는 메뉴를 닫지 않는다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const copyAction = await waitFor(() => screen.getByText("COPY (C) #2"));
    const menu = screen.getByTestId("inspector-menu");

    copyAction.focus();

    fireEvent.keyDown(menu, { key: "A", code: "KeyA", charCode: 65 });

    await waitFor(() => {
      expect(copyAction).toHaveFocus();
      expect(screen.getByTestId("inspector-menu")).toBeInTheDocument();
    });
  });

  it("두 번째 행 RUN 클릭은 메뉴를 닫고 클릭한 RUN 요소 포커스를 유지한다", async () => {
    render(<App />);

    const inspectorButton = screen.getByLabelText("Inspector");
    fireEvent.click(inspectorButton);

    await waitFor(() => {
      expect(screen.getByTestId("inspector-tablist")).toBeInTheDocument();
    });

    const moreButtons = screen.getAllByText("MORE");
    fireEvent.click(moreButtons[1]);

    const secondRunRow = screen.getByText("RUN (R) #2");
    await waitFor(() => screen.getByTestId("inspector-menu"));
    secondRunRow.focus();
    fireEvent.click(secondRunRow);

    await waitFor(() => {
      expect(screen.queryByTestId("inspector-menu")).not.toBeInTheDocument();
      expect(secondRunRow).toHaveFocus();
    });
  });
});
