import { describe, expect, it, vi, beforeEach } from "vitest";
import { renderHook, waitFor } from "@testing-library/react";
import { useUpdateCheck } from "./useUpdateCheck";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

describe("useUpdateCheck", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it("업데이트 확인 성공 시 checking을 종료하고 updateInfo를 채운다", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_update") {
        return {
          has_update: true,
          latest: "1.2.3",
          release_url: "https://example.com/release",
          release_name: "v1.2.3",
        };
      }
      return undefined;
    });

    const { result } = renderHook(() => useUpdateCheck());
    expect(result.current.checking).toBe(true);

    await waitFor(() => {
      expect(result.current.checking).toBe(false);
    });

    expect(result.current.updateInfo).toEqual({
      latest: "1.2.3",
      releaseUrl: "https://example.com/release",
      releaseName: "v1.2.3",
    });
    expect(result.current.checkError).toBeNull();
  });

  it("업데이트가 없으면 updateInfo를 비워 둔다", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_update") {
        return { has_update: false, latest: "1.0.0", release_url: "", release_name: "" };
      }
      return undefined;
    });

    const { result } = renderHook(() => useUpdateCheck());
    await waitFor(() => {
      expect(result.current.checking).toBe(false);
    });
    expect(result.current.updateInfo).toBeNull();
  });

  it("업데이트 확인 실패 시 checkError를 남긴다", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "check_for_update") {
        throw new Error("network down");
      }
      return undefined;
    });

    const { result } = renderHook(() => useUpdateCheck());

    await waitFor(() => {
      expect(result.current.checking).toBe(false);
    });

    expect(result.current.checkError).toContain("network down");
    expect(result.current.updateInfo).toBeNull();
  });
});
