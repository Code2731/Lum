import { test, expect } from "@playwright/test";
import { setupTauriMock } from "./setup/tauri-mock";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(`(${setupTauriMock.toString()})();`);
  await page.goto("/?workspace-lab=1");
  await expect(page.getByRole("heading", { name: "LUM 작업 공간 실험" })).toBeVisible();
});

test("패널 이동과 크기 변경 후에도 두 터미널을 다시 생성하지 않는다", async ({ page }) => {
  const spawnIds = () => page.evaluate(() => {
    const state = window as unknown as { __lumTest: { getInvokeCalls(): { cmd: string; args: { id?: string } }[] } };
    return state.__lumTest.getInvokeCalls().filter(call => call.cmd === "spawn_pty").map(call => call.args.id);
  });
  await expect.poll(spawnIds).toHaveLength(2);
  const original = await spawnIds();
  const terminal = page.getByRole("region", { name: "터미널 1", exact: true });
  const canvas = terminal.locator(".xterm");
  await expect(canvas).toHaveCount(1);
  await canvas.evaluate(element => element.setAttribute("data-session-marker", "preserved"));
  await page.getByLabel("터미널 1 위치").selectOption("3");
  await page.getByLabel("작업 공간 열 비율").fill("70");
  await expect(canvas).toHaveAttribute("data-session-marker", "preserved");
  // 완료를 테스트에서 제어해 응답 도중 위치 변경을 확실히 검증한다.
  await page.evaluate(() => {
    const state = window as unknown as {
      __TAURI_INTERNALS__: { invoke(cmd: string, args?: unknown): Promise<unknown> };
      __lumTest: { emitTauriEvent(event: string, payload: unknown): void };
      __lumCompleteStream?: () => void;
    };
    const originalInvoke = state.__TAURI_INTERNALS__.invoke;
    state.__TAURI_INTERNALS__.invoke = (cmd, args) => {
      if (cmd !== "stream_ai_command") return originalInvoke(cmd, args);
      return new Promise(resolve => {
        state.__lumTest.emitTauriEvent("xllm_token", "Mock AI 응답: ");
        state.__lumCompleteStream = () => {
          state.__lumTest.emitTauriEvent("xllm_token", "도킹 검증");
          resolve(null);
        };
      });
    };
  });
  await page.getByLabel("AI 질문").fill("도킹 검증");
  await page.getByRole("button", { name: "보내기", exact: true }).click();
  await expect(page.getByText("AI 상태: 응답 중")).toBeVisible();
  await page.getByLabel("AI 대화 위치").selectOption("1");
  await expect(page.getByText("AI 상태: 응답 중")).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __lumCompleteStream(): void }).__lumCompleteStream();
  });
  await expect(page.getByText(/Mock AI 응답: 도킹 검증/)).toBeVisible();
  expect(await spawnIds()).toEqual(original);
  await page.screenshot({ path: "test-results/workspace-lab-desktop.png" });
  await page.reload();
  await expect(page.getByLabel("터미널 1 위치")).toHaveValue("3");
  await expect(page.getByLabel("작업 공간 열 비율")).toHaveValue("70");
});

test("좁은 화면에서 패널이 가로로 넘치지 않고 세로로 배치된다", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const panels = page.locator(".workspace-panel");
  await expect(panels).toHaveCount(4);
  const boxes = await panels.evaluateAll(elements => elements.map(element => {
    const rect = element.getBoundingClientRect();
    return { left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom };
  }));
  for (const box of boxes) {
    expect(box.left).toBeGreaterThanOrEqual(0);
    expect(box.right).toBeLessThanOrEqual(390);
  }
  for (let index = 1; index < boxes.length; index++) {
    expect(boxes[index].top).toBeGreaterThanOrEqual(boxes[index - 1].bottom);
  }
  await page.screenshot({ path: "test-results/workspace-lab-mobile.png" });
});
