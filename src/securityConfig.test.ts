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

function loadDefaultCapability(): {
  identifier: string;
  permissions: unknown[];
} {
  return JSON.parse(
    readFileSync(resolve(process.cwd(), "src-tauri/capabilities/default.json"), "utf8"),
  );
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

  it("프로덕션 CSP script-src는 self만 허용하고 wasm/unsafe-eval을 허용하지 않는다", () => {
    const csp = loadTauriConfig().app.security.csp;
    expect(csp["script-src"].trim()).toBe("'self'");
    expect(csp["script-src"]).not.toContain("unsafe-eval");
    expect(csp["script-src"]).not.toContain("wasm");
  });

  it("프로덕션 CSP는 iframe을 전면 차단한다", () => {
    const csp = loadTauriConfig().app.security.csp;
    expect(csp["frame-src"]).toBe("'none'");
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

describe("tauri capability permissions", () => {
  it("opener 권한은 http/https URL과 탐색기 노출만 허용한다", () => {
    const capability = loadDefaultCapability();
    const permissions = capability.permissions;

    expect(permissions).not.toContain("opener:default");
    expect(permissions).not.toContain("opener:allow-open-path");
    expect(permissions).toContain("opener:allow-reveal-item-in-dir");

    const openUrlPermission = permissions.find(
      (permission): permission is { identifier: string; allow?: Array<{ url?: string }> } =>
        typeof permission === "object" &&
        permission !== null &&
        (permission as { identifier?: unknown }).identifier === "opener:allow-open-url",
    );
    expect(openUrlPermission).toBeTruthy();
    const allowedUrls = (openUrlPermission?.allow ?? [])
      .map((entry) => entry.url)
      .filter((url): url is string => typeof url === "string")
      .sort();
    expect(allowedUrls).toEqual(["http://*", "https://*", "mailto:*"]);

    const serialized = JSON.stringify(permissions);
    expect(serialized).not.toContain("opener:allow-open-path");
    expect(serialized).not.toContain('"dialog:');
    expect(serialized).not.toContain('"global-shortcut:');
    expect(serialized).not.toContain('"shell:');
    expect(serialized).not.toContain('"fs:');

    expect(permissions).not.toContain("core:default");
    const corePermissions = permissions
      .filter((permission): permission is string => typeof permission === "string")
      .filter((permission) => permission.startsWith("core:"))
      .sort();
    expect(corePermissions).toEqual([
      "core:event:allow-listen",
      "core:event:allow-unlisten",
      "core:window:allow-close",
      "core:window:allow-is-maximized",
      "core:window:allow-minimize",
      "core:window:allow-start-dragging",
      "core:window:allow-start-resize-dragging",
      "core:window:allow-toggle-maximize",
    ]);
  });
});
