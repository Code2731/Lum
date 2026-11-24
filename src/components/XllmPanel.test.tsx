import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import XllmPanel from "./XllmPanel";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

function mockInvoke() {
  mockInvokeWith({});
}

function mockInvokeWith(overrides: {
  configBackend?: string | null;
  infoRequested?: string | null;
  infoRequestedRaw?: string | null;
  infoActive?: string | null;
  infoSupported?: string[];
  infoRequestedAdjusted?: boolean;
  infoActiveMatchesRequested?: boolean;
}) {
  const configBackend = overrides.configBackend === undefined ? "zvec" : overrides.configBackend;
  const infoRequested = overrides.infoRequested === undefined ? "zvec" : overrides.infoRequested;
  const infoRequestedRaw = overrides.infoRequestedRaw === undefined ? infoRequested : overrides.infoRequestedRaw;
  const infoActive = overrides.infoActive === undefined ? "local-cosine" : overrides.infoActive;
  const infoSupported = overrides.infoSupported ?? ["local-cosine", "zvec"];
  const infoRequestedAdjusted =
    overrides.infoRequestedAdjusted ?? infoRequestedRaw !== infoRequested;
  const infoActiveMatchesRequested =
    overrides.infoActiveMatchesRequested ?? infoRequested === infoActive;
  invokeMock.mockImplementation((cmd: string, args?: unknown) => {
    if (cmd === "load_app_config") {
      return Promise.resolve(
        configBackend === null
          ? {}
          : {
              recall_vector_backend: configBackend,
            },
      );
    }
    if (cmd === "recall_backend_info") {
      return Promise.resolve({
        requested_raw: infoRequestedRaw,
        requested: infoRequested,
        active: infoActive,
        supported: infoSupported,
        requested_adjusted: infoRequestedAdjusted,
        active_matches_requested: infoActiveMatchesRequested,
      });
    }
    if (cmd === "save_recall_vector_backend") {
      return Promise.resolve(args ?? {});
    }
    if (cmd === "list_embed_candidates") {
      return Promise.resolve([]);
    }
    if (cmd === "list_lora_candidates") {
      return Promise.resolve([]);
    }
    if (cmd === "embed_loaded_info") {
      return Promise.resolve(null);
    }
    if (cmd === "save_xllm_settings") {
      return Promise.resolve({});
    }
    return Promise.resolve({});
  });
}

describe("XllmPanel", () => {
beforeEach(() => {
  invokeMock.mockReset();
  mockInvoke();
});

function setupClipboardWriteMock() {
  type WriteSpy = ReturnType<typeof vi.fn>;
  type RestoreSpy = ReturnType<typeof vi.spyOn>;
  const writeText = vi.fn().mockResolvedValue(undefined);
  const nav = globalThis.navigator as Navigator & {
    clipboard?: { writeText: WriteSpy };
  };
  const originalClipboard = nav.clipboard;

  if (originalClipboard) {
    return {
      writeText,
      restore: vi.spyOn(originalClipboard, "writeText").mockResolvedValue(undefined) as RestoreSpy,
    };
  }

  Object.defineProperty(globalThis.navigator, "clipboard", {
    value: { writeText },
    configurable: true,
  });

  return {
    writeText,
    restore: null as RestoreSpy | null,
  };
}

  it("Recall 백엔드 섹션에서 active 상태를 표시한다", async () => {
    render(<XllmPanel onClose={vi.fn()} />);

    await waitFor(() => {
      expect(screen.getAllByText("먼저 선택").length).toBeGreaterThan(0);
      expect(screen.getAllByText("마지막 새로고침").length).toBeGreaterThan(0);
      expect(invokeMock).toHaveBeenCalledWith("recall_backend_info", undefined);
      expect(screen.getByText("active: local-cosine")).toBeInTheDocument();
    });
  });

  it("상단 설정 저장 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ message: "설정 저장 API 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 설정 저장 API 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 오류 텍스트를 복사할 수 있다", async () => {
    invokeMock.mockReset();
    const clipboardMock = setupClipboardWriteMock();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ message: "설정 저장 API 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByRole("button", { name: "오류 텍스트 복사" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "오류 텍스트 복사" }));

    if (clipboardMock.restore) {
      expect(clipboardMock.restore).toHaveBeenCalledWith("저장 실패: 설정 저장 API 오류");
      clipboardMock.restore.mockRestore();
    } else {
      expect(clipboardMock.writeText).toHaveBeenCalledWith("저장 실패: 설정 저장 API 오류");
    }

    expect(await screen.findByText("저장 실패: 설정 저장 API 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message 없는 객체 오류는 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({});
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 객체 message가 숫자면 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ message: 503 });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 503")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 객체 message가 Error여도 내부 메시지를 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ message: new Error("중첩 오류") });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 중첩 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 객체 error 필드 문자열도 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ error: "백엔드 에러 필드" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 백엔드 에러 필드")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 객체 error 필드가 Error여도 내부 메시지를 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ error: new Error("중첩 error 필드") });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 중첩 error 필드")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message가 빈 문자열이면 error 필드로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({ message: "   ", error: "error 필드 폴백" });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: error 필드 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message가 비어 있으면 errorMessage 필드로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({ message: " ", errorMessage: "errorMessage 폴백" });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: errorMessage 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message/errorMessage가 비어 있으면 error_description으로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          errorMessage: " ",
          error_description: "error_description 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: error_description 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 snake_case가 비어 있으면 errorDescription으로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          errorMessage: " ",
          error_description: "\n",
          errorDescription: "errorDescription 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: errorDescription 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 details 배열에서 첫 유효 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          detail: " ",
          details: [{ msg: " " }, { reason: "details 배열 reason 메시지" }],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: details 배열 reason 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 statusText/status가 비어 있으면 code를 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: [],
          detail: " ",
          details: [],
          reason: " ",
          msg: " ",
          statusText: "",
          status: " ",
          code: "ECONNREFUSED",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: ECONNREFUSED")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message가 비어 있으면 messages 배열의 첫 유효 값을 사용한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: " ",
          messages: [" ", "messages 배열 폴백"],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: messages 배열 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 details까지 비어 있으면 description으로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          detail: " ",
          details: [],
          description: "description 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: description 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 description까지 비어 있으면 title로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          detail: " ",
          details: [],
          description: " ",
          title: "title 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: title 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message와 error/cause가 함께 있으면 message를 우선 사용한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "message 우선",
          error: "error 후보",
          cause: "cause 후보",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: message 우선")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message와 error가 비어 있으면 cause로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({ message: "", error: "   ", cause: "cause 폴백" });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: cause 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message/error/cause가 비어 있으면 detail로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({ message: "", error: "  ", cause: "   ", detail: "detail 폴백" });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: detail 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 detail까지 비어 있으면 reason으로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: "  ",
          cause: "   ",
          detail: "\n",
          reason: "reason 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: reason 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 reason까지 비어 있으면 msg로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          cause: "\t",
          detail: "  ",
          reason: "   ",
          msg: "msg 폴백",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: msg 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 detail 배열의 msg를 파싱해 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          cause: " ",
          detail: [{ msg: "배열 detail 메시지" }],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 배열 detail 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 detail 배열에서 첫 유효 메시지를 선택한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          cause: " ",
          detail: [{ msg: "   " }, { reason: "두번째 reason 메시지" }, { msg: "세번째" }],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 두번째 reason 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 순환 detail 배열은 기본 문구로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        const cyclicDetail: unknown[] = [];
        cyclicDetail.push(cyclicDetail);
        return Promise.reject({
          message: "",
          error: " ",
          cause: " ",
          detail: cyclicDetail,
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message가 비어 있고 error/cause가 있으면 error를 우선 사용한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "   ",
          error: "error 우선",
          cause: "cause 후보",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: error 우선")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 message/error가 비어 있으면 errors 배열로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: ["errors 배열 폴백"],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: errors 배열 폴백")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 errors 배열 객체 항목에서도 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: [{ msg: "errors 객체 항목 메시지" }],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: errors 객체 항목 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 response.data 중첩 객체에서 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: " ",
          error: "\n",
          errors: [],
          response: {
            data: {
              error: {
                message: "response.data 중첩 메시지",
              },
            },
          },
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: response.data 중첩 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 body 배열에서도 첫 유효 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: [],
          body: [{ msg: " " }, { reason: "body 배열 reason 메시지" }],
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: body 배열 reason 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 statusText 필드 문자열을 폴백 메시지로 사용한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: [],
          cause: "\n",
          detail: " ",
          reason: "",
          msg: " ",
          statusText: "Service Unavailable",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: Service Unavailable")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 statusText가 비어 있으면 status 숫자를 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          message: "",
          error: " ",
          errors: [],
          cause: " ",
          detail: " ",
          reason: " ",
          msg: " ",
          statusText: "\n",
          status: 429,
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 429")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 객체 error 필드가 숫자면 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ error: 503 });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 503")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 공백 message 객체 오류도 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject({ message: "   " });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 숫자 오류를 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject(503);
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 503")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 boolean 오류를 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject(false);
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: false")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 bigint 오류를 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject(9007199254740993n);
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 9007199254740993")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 symbol 오류를 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject(Symbol("network"));
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: Symbol(network)")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 공백 문자열 오류는 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject("   ");
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 JSON 문자열 오류에서 내부 message를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject('{ "message": "JSON 문자열 내부 메시지" }');
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: JSON 문자열 내부 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 잘못된 JSON 문자열 오류는 원문 문자열을 유지한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject("{ broken json");
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: { broken json")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 알려진 키가 없어도 커스텀 필드의 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          payload: {
            general: [" ", "커스텀 필드 메시지"],
          },
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 커스텀 필드 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 JSON 문자열의 커스텀 배열 필드도 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject('{ "payload": [{ "note": " " }, { "note": "JSON 커스텀 메시지" }] }');
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: JSON 커스텀 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 커스텀 숫자 메타데이터보다 중첩 객체 메시지를 우선한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          timestamp: 1712345678901,
          payload: { note: "중첩 객체 우선 메시지" },
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 중첩 객체 우선 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 커스텀 필드가 원시값뿐이면 해당 값을 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject({
          requestId: "REQ-2026-05-29",
        });
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: REQ-2026-05-29")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 빈 Error.message는 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") return Promise.reject(new Error("   "));
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 빈 Error.message여도 errors 필드에서 메시지를 추출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        const errorWithErrors = Object.assign(new Error(" "), {
          errors: [{ message: "Error.errors 내부 메시지" }],
        });
        return Promise.reject(errorWithErrors);
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: Error.errors 내부 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 빈 Error.message여도 statusText 필드를 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        const errorWithStatus = Object.assign(new Error(" "), {
          statusText: "Bad Gateway",
        });
        return Promise.reject(errorWithStatus);
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: Bad Gateway")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 Error.cause의 내부 메시지를 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        return Promise.reject(
          Object.assign(new Error(""), { cause: new Error("원인 메시지") }),
        );
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 원인 메시지")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 순환 Error.cause는 기본 문구로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        const cyclic = new Error("");
        (cyclic as Error & { cause?: unknown }).cause = cyclic;
        return Promise.reject(cyclic);
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("상단 설정 저장 실패 시 순환 error 필드 객체는 기본 문구로 폴백한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_xllm_settings") {
        const cyclic: { error?: unknown } = {};
        cyclic.error = cyclic;
        return Promise.reject(cyclic);
      }
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByRole("button", { name: "설정 저장" });
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("Recall 백엔드 저장 클릭 시 save_recall_vector_backend를 호출한다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "zvec",
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: "zvec",
      });
    });
  });

  it("local-cosine 선택이 변경 상태일 때 저장하면 backend null로 보낸다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "local-cosine",
      infoRequestedRaw: "zvec",
      infoRequested: "zvec",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: false,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeEnabled();
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: null,
      });
    });
  });

  it("지원 목록에 없는 설정값이 local-cosine으로 정규화되면 저장 버튼이 비활성화된다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "custom-db",
      infoRequestedRaw: "custom-db",
      infoRequested: "local-cosine",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
    expect(screen.getByTestId("recall-backend-warning")).toBeInTheDocument();
  });

  it("active/fallback도 지원 목록에 없으면 첫 supported 값으로 저장한다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "custom-db",
      infoRequestedRaw: "custom-db",
      infoRequested: "local-cosine",
      infoActive: "custom-active",
      infoSupported: ["zvec"],
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: "zvec",
      });
    });
  });

  it("기본값 버튼 클릭 시 backend null로 저장한다", async () => {
    render(<XllmPanel onClose={vi.fn()} />);

    const resetButton = await screen.findByTestId("recall-backend-reset");
    fireEvent.click(resetButton);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: null,
      });
    });
  });

  it("이미 기본값 상태면 기본값 버튼이 비활성화된다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: null,
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const resetButton = await screen.findByTestId("recall-backend-reset");
    expect(resetButton).toBeDisabled();
  });

  it("비활성화된 기본값 버튼 클릭은 save_recall_vector_backend를 호출하지 않는다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: null,
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const resetButton = await screen.findByTestId("recall-backend-reset");
    expect(resetButton).toBeDisabled();
    fireEvent.click(resetButton);

    const saveCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "save_recall_vector_backend",
    );
    expect(saveCalls.length).toBe(0);
  });

  it("이미 기본값 상태면 저장 버튼도 비활성화된다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: null,
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
  });

  it("비활성화된 저장 버튼 클릭은 save_recall_vector_backend를 호출하지 않는다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: null,
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
    fireEvent.click(saveButton);

    const saveCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "save_recall_vector_backend",
    );
    expect(saveCalls.length).toBe(0);
  });

  it("이미 zvec 상태면 저장 버튼이 비활성화된다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "zvec",
      infoRequestedRaw: "zvec",
      infoRequested: "zvec",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: false,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
  });

  it("supported 목록에 공백이 섞여도 zvec 키를 정규화해 저장 noop을 유지한다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "zvec",
      infoRequestedRaw: "zvec",
      infoRequested: "zvec",
      infoActive: "local-cosine",
      infoSupported: ["  zvec  "],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: false,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
  });

  it("supported 목록이 대소문자/alias여도 정규화해 zvec 저장 noop을 유지한다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "ZVEC",
      infoRequestedRaw: "zvec",
      infoRequested: "zvec",
      infoActive: "local-cosine",
      infoSupported: ["  Z-VEC  ", "LOCAL_COSINE", "localcosine"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: false,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
  });

  it("legacy local-cosine raw 상태도 저장 버튼이 비활성화된다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "local-cosine",
      infoRequestedRaw: "local-cosine",
      infoRequested: "local-cosine",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    expect(saveButton).toBeDisabled();
  });

  it("legacy local-cosine raw 상태에서는 기본값 버튼으로 override 제거가 가능하다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "local-cosine",
      infoRequestedRaw: "local-cosine",
      infoRequested: "local-cosine",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const resetButton = await screen.findByTestId("recall-backend-reset");
    expect(resetButton).toBeEnabled();
    fireEvent.click(resetButton);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: null,
      });
    });
  });

  it("legacy LOCAL_COSINE raw 상태도 저장은 비활성화되고 기본값으로 override 제거가 가능하다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: " LOCAL_COSINE ",
      infoRequestedRaw: " LOCAL_COSINE ",
      infoRequested: "local-cosine",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: true,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    const resetButton = await screen.findByTestId("recall-backend-reset");
    expect(saveButton).toBeDisabled();
    expect(resetButton).toBeEnabled();

    fireEvent.click(resetButton);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: null,
      });
    });
  });

  it("custom-db 정규화 상태에서는 저장은 비활성화되지만 기본값으로 override 제거는 가능하다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: "custom-db",
      infoRequestedRaw: "custom-db",
      infoRequested: "local-cosine",
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: true,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    const resetButton = await screen.findByTestId("recall-backend-reset");
    expect(saveButton).toBeDisabled();
    expect(resetButton).toBeEnabled();

    fireEvent.click(resetButton);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_recall_vector_backend", {
        backend: null,
      });
    });
  });

  it("정상 기본 상태에서는 경고 배너가 표시되지 않는다", async () => {
    invokeMock.mockReset();
    mockInvokeWith({
      configBackend: null,
      infoRequestedRaw: null,
      infoRequested: null,
      infoActive: "local-cosine",
      infoSupported: ["local-cosine", "zvec"],
      infoRequestedAdjusted: false,
      infoActiveMatchesRequested: true,
    });
    render(<XllmPanel onClose={vi.fn()} />);

    await screen.findByTestId("recall-backend-save");
    expect(screen.queryByTestId("recall-backend-warning")).toBeNull();
  });

  it("새로고침 버튼 클릭 시 recall_backend_info를 다시 호출한다", async () => {
    render(<XllmPanel onClose={vi.fn()} />);

    await screen.findByTestId("recall-backend-save");
    const initialCalls = invokeMock.mock.calls.filter(
      (c) => c[0] === "recall_backend_info",
    ).length;

    const refreshButton = screen.getByTestId("recall-backend-refresh");
    fireEvent.click(refreshButton);

    await waitFor(() => {
      const afterCalls = invokeMock.mock.calls.filter(
        (c) => c[0] === "recall_backend_info",
      ).length;
      expect(afterCalls).toBeGreaterThan(initialCalls);
    });
  });

  it("recall backend 상태 조회 실패 시 원인 메시지를 표시하고 저장 액션은 비활성화된다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") return Promise.reject({ message: "조회 API 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    expect(await screen.findByText("상태 조회 실패: 조회 API 오류")).toBeInTheDocument();
    expect(screen.getByTestId("recall-backend-save")).toBeDisabled();
    expect(screen.getByTestId("recall-backend-reset")).toBeDisabled();
  });

  it("recall backend 상태 조회 실패 시 message 없는 객체 오류는 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") return Promise.reject({});
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    expect(await screen.findByText("상태 조회 실패: 알 수 없는 오류")).toBeInTheDocument();
    expect(screen.getByTestId("recall-backend-save")).toBeDisabled();
    expect(screen.getByTestId("recall-backend-reset")).toBeDisabled();
  });

  it("recall backend 저장 실패 시 객체 오류도 메시지 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") {
        return Promise.resolve({
          recall_vector_backend: "zvec",
        });
      }
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_recall_vector_backend") {
        return Promise.reject({ message: "저장 API 오류" });
      }
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve(args ?? {});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    fireEvent.click(saveButton);

    expect(await screen.findByText("저장 실패: 저장 API 오류")).toBeInTheDocument();
  });

  it("recall backend 저장 실패 시 오류 텍스트를 복사할 수 있다", async () => {
    const clipboardMock = setupClipboardWriteMock();
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") {
        return Promise.resolve({
          recall_vector_backend: "zvec",
        });
      }
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "save_recall_vector_backend") {
        return Promise.reject({ message: "저장 API 오류" });
      }
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve(args ?? {});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const saveButton = await screen.findByTestId("recall-backend-save");
    fireEvent.click(saveButton);

    expect(await screen.findByRole("button", { name: "오류 텍스트 복사" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "오류 텍스트 복사" }));

    if (clipboardMock.restore) {
      expect(clipboardMock.restore).toHaveBeenCalledWith("저장 실패: 저장 API 오류");
      clipboardMock.restore.mockRestore();
    } else {
      expect(clipboardMock.writeText).toHaveBeenCalledWith("저장 실패: 저장 API 오류");
    }
  });

  it("recall backend 기본값 복원 실패 시 객체 오류도 메시지 문자열로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") {
        return Promise.resolve({
          recall_vector_backend: "zvec",
        });
      }
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: "zvec",
          requested: "zvec",
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: false,
        });
      }
      if (cmd === "save_recall_vector_backend") {
        return Promise.reject({ message: "기본값 저장 오류" });
      }
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve(args ?? {});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const resetButton = await screen.findByTestId("recall-backend-reset");
    fireEvent.click(resetButton);

    expect(await screen.findByText("기본값 복원 실패: 기본값 저장 오류")).toBeInTheDocument();
  });

  it("LAN 검색 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "discover_lan_llm_servers") return Promise.reject({ message: "LAN 탐색 API 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const discoverButton = await screen.findByRole("button", { name: "검색" });
    expect(screen.getAllByText("먼저 검색").length).toBeGreaterThan(0);
    expect(screen.getByText("다음 서버 선택")).toBeInTheDocument();
    expect(screen.getByText("마지막 적용")).toBeInTheDocument();
    expect(screen.getByText("같은 네트워크의 후보를 찾고, 원하는 서버를 고른 뒤 바로 현재 백엔드에 적용합니다.")).toBeInTheDocument();
    fireEvent.click(discoverButton);

    expect(await screen.findByText("검색 실패: LAN 탐색 API 오류")).toBeInTheDocument();
  });

  it("LAN 검색 실패 시 문자열 오류를 그대로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "discover_lan_llm_servers") return Promise.reject("LAN 타임아웃");
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const discoverButton = await screen.findByRole("button", { name: "검색" });
    fireEvent.click(discoverButton);

    expect(await screen.findByText("검색 실패: LAN 타임아웃")).toBeInTheDocument();
  });

  it("LAN 서버 적용 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "discover_lan_llm_servers") {
        return Promise.resolve([{
          ip: "127.0.0.2",
          port: 1234,
          kind: "open_ai_compat",
          url: "http://127.0.0.2:1234",
          models: ["qwen2.5-coder-7b"],
          latency_ms: 12,
        }]);
      }
      if (cmd === "save_xllm_base_url") return Promise.reject({ message: "백엔드 적용 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const discoverButton = await screen.findByRole("button", { name: "검색" });
    fireEvent.click(discoverButton);
    const applyButton = await screen.findByRole("button", { name: "사용" });
    fireEvent.click(applyButton);

    expect(await screen.findByText("적용 실패: 백엔드 적용 오류")).toBeInTheDocument();
  });

  it("LAN 서버 적용 실패 시 message 없는 객체 오류는 기본 문구로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "discover_lan_llm_servers") {
        return Promise.resolve([{
          ip: "127.0.0.3",
          port: 8080,
          kind: "open_ai_compat",
          url: "http://127.0.0.3:8080",
          models: ["qwen2.5-coder-7b"],
          latency_ms: 21,
        }]);
      }
      if (cmd === "save_xllm_base_url") return Promise.reject({});
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const discoverButton = await screen.findByRole("button", { name: "검색" });
    fireEvent.click(discoverButton);
    const applyButton = await screen.findByRole("button", { name: "사용" });
    fireEvent.click(applyButton);

    expect(await screen.findByText("적용 실패: 알 수 없는 오류")).toBeInTheDocument();
  });

  it("LAN 서버 적용 실패 시 문자열 오류를 그대로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "discover_lan_llm_servers") {
        return Promise.resolve([{
          ip: "127.0.0.4",
          port: 5000,
          kind: "open_ai_compat",
          url: "http://127.0.0.4:5000",
          models: ["qwen2.5-coder-7b"],
          latency_ms: 17,
        }]);
      }
      if (cmd === "save_xllm_base_url") return Promise.reject("LAN 적용 타임아웃");
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const discoverButton = await screen.findByRole("button", { name: "검색" });
    fireEvent.click(discoverButton);
    const applyButton = await screen.findByRole("button", { name: "사용" });
    fireEvent.click(applyButton);

    expect(await screen.findByText("적용 실패: LAN 적용 타임아웃")).toBeInTheDocument();
  });

  it("임베디드 추론 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    const clipboardMock = setupClipboardWriteMock();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "embed_loaded_info") return Promise.resolve("/tmp/test/model.gguf");
      if (cmd === "embed_infer_stream") return Promise.reject({ message: "임베디드 추론 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const promptInput = await screen.findByPlaceholderText("Hello, world!");
    fireEvent.change(promptInput, { target: { value: "안녕" } });

    const inferButton = await screen.findByRole("button", { name: /임베디드 추론/ });
    fireEvent.click(inferButton);

    expect(await screen.findByText("❌ 임베디드 추론 오류")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "오류 텍스트 복사" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "오류 텍스트 복사" }));

    if (clipboardMock.restore) {
      expect(clipboardMock.restore).toHaveBeenCalledWith("❌ 임베디드 추론 오류");
      clipboardMock.restore.mockRestore();
    } else {
      expect(clipboardMock.writeText).toHaveBeenCalledWith("❌ 임베디드 추론 오류");
    }
  });

  it("로드된 ISQ 모델을 선택한 모델과 동일하게 표시한다", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "embed_loaded_info") return Promise.resolve("/tmp/models/base+isq:Auto4");
      if (cmd === "list_embed_candidates") return Promise.resolve([{
        folder: "/tmp/models/base",
        folder_label: "base",
        gguf_files: [],
        has_safetensors: true,
      }]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "recall_backend_info") return Promise.resolve({
        requested_raw: null,
        requested: null,
        active: "local-cosine",
        supported: ["local-cosine"],
        requested_adjusted: false,
        active_matches_requested: true,
      });
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);
    expect(await screen.findByRole("button", { name: /로드됨 \(재로드\)/ })).toBeInTheDocument();
  });

  it("임베디드 로드 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "list_embed_candidates") {
        return Promise.resolve([{
          folder: "/tmp/models/qwen",
          folder_label: "qwen",
          gguf_files: ["qwen.gguf"],
          has_safetensors: false,
        }]);
      }
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_load_gguf") return Promise.reject({ message: "모델 로드 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const loadButton = await screen.findByRole("button", { name: /임베디드 로드|교체|재로드/ });
    fireEvent.click(loadButton);

    expect(await screen.findByText("❌ 모델 로드 오류")).toBeInTheDocument();
  });

  it("임베디드 로드 실패 시 Error 인스턴스 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "embed_loaded_info") return Promise.resolve(null);
      if (cmd === "list_embed_candidates") {
        return Promise.resolve([{
          folder: "/tmp/models/qwen",
          folder_label: "qwen",
          gguf_files: ["qwen.gguf"],
          has_safetensors: false,
        }]);
      }
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_load_gguf") return Promise.reject(new Error("모델 로드 예외"));
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve({});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const loadButton = await screen.findByRole("button", { name: /임베디드 로드|교체|재로드/ });
    fireEvent.click(loadButton);

    expect(await screen.findByText("❌ 모델 로드 예외")).toBeInTheDocument();
  });

  it("임베디드 언로드 실패 시 객체 오류를 사람이 읽을 수 있는 메시지로 노출한다", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "load_app_config") return Promise.resolve({});
      if (cmd === "recall_backend_info") {
        return Promise.resolve({
          requested_raw: null,
          requested: null,
          active: "local-cosine",
          supported: ["local-cosine", "zvec"],
          requested_adjusted: false,
          active_matches_requested: true,
        });
      }
      if (cmd === "embed_loaded_info") return Promise.resolve("/tmp/test/model.gguf");
      if (cmd === "list_embed_candidates") return Promise.resolve([]);
      if (cmd === "list_lora_candidates") return Promise.resolve([]);
      if (cmd === "embed_unload") return Promise.reject({ message: "모델 언로드 오류" });
      if (cmd === "save_recall_vector_backend") return Promise.resolve(args ?? {});
      if (cmd === "save_xllm_settings") return Promise.resolve({});
      return Promise.resolve(args ?? {});
    });

    render(<XllmPanel onClose={vi.fn()} />);

    const unloadText = await screen.findByText("🗑 언로드");
    const unloadButton = unloadText.closest("button");
    expect(unloadButton).not.toBeNull();
    if (unloadButton) fireEvent.click(unloadButton);

    expect(await screen.findByText("❌ 모델 언로드 오류")).toBeInTheDocument();
  });
});
