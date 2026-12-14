import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

/**
 * Tauri 보안 설정 회귀 가드.
 * CSP가 다시 null로 돌아가거나 IPC 허용이 빠지면 XSS → Tauri 커맨드(셸 포함) 접근이 열린다.
 * 런타임 검증은 아니지만, 설정이 조용히 약화되는 것을 막는다.
 */
function loadTauriConfig(): any {
  return JSON.parse(readFileSync(resolve(process.cwd(), "src-tauri/tauri.conf.json"), "utf8"));
}

describe("tauri security config", () => {
  it("프로덕션 CSP가 켜져 있고 Tauri IPC를 허용한다", () => {
    const security = loadTauriConfig().app.security;
    expect(security.csp).toBeTruthy();
    expect(security.csp["connect-src"]).toContain("ipc:");
    expect(security.csp["connect-src"]).toContain("http://ipc.localhost");
    expect(security.csp["script-src"]).toBeTruthy();
  });

  it("개발 CSP(devCsp)가 Vite HMR WebSocket을 허용한다", () => {
    const security = loadTauriConfig().app.security;
    expect(security.devCsp).toBeTruthy();
    expect(security.devCsp["connect-src"]).toContain("ws://");
  });

  it("프로덕션 CSP가 외부 스크립트/스타일 origin을 허용하지 않는다", () => {
    const csp = loadTauriConfig().app.security.csp;
    expect(csp["default-src"]).not.toMatch(/https?:\/\//);
    expect(csp["script-src"]).toBeTruthy();
    expect(csp["script-src"]).not.toMatch(/https?:\/\//);
    expect(csp["style-src"]).toBeTruthy();
    expect(csp["style-src"]).not.toMatch(/https?:\/\//);
  });

  it("개발 CSP도 외부 CDN 스크립트/스타일을 허용하지 않는다", () => {
    const devCsp = loadTauriConfig().app.security.devCsp;
    expect(devCsp["script-src"]).not.toMatch(/https?:\/\//);
    expect(devCsp["style-src"]).not.toMatch(/https?:\/\//);
  });
});
