import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export function resolveCargo({ env = process.env, platform = process.platform, home = homedir(), exists = existsSync } = {}) {
  const paths = platform === "win32" ? path.win32 : path.posix;
  const executable = platform === "win32" ? "cargo.exe" : "cargo";
  const searchPath = env.PATH ?? env.Path ?? env.path ?? "";
  const candidates = [
    ...(env.CARGO_HOME ? [paths.join(env.CARGO_HOME, "bin", executable)] : []),
    ...searchPath.split(platform === "win32" ? ";" : ":").filter(Boolean)
      .map((directory) => paths.join(directory.replace(/^"|"$/g, ""), executable)),
    paths.join(home, ".cargo", "bin", executable),
  ];
  return candidates.find((candidate) => paths.isAbsolute(candidate) && exists(candidate)) ?? null;
}

export function cargoEnvironment(cargo, env = process.env, platform = process.platform) {
  const paths = platform === "win32" ? path.win32 : path.posix;
  const result = { ...env };
  const oldPath = env.PATH ?? env.Path ?? env.path ?? "";
  if (platform === "win32") {
    // Windows에서는 PATH 대소문자 중복이 다른 검색 경로를 선택할 수 있다.
    for (const key of Object.keys(result)) if (key.toLowerCase() === "path") delete result[key];
  }
  result.PATH = [paths.dirname(cargo), oldPath].filter(Boolean).join(platform === "win32" ? ";" : ":");
  return result;
}

export function buildCargoArgs(manifest, args) {
  const embedded = args.includes("--embedded-ai");
  const appArgs = args.filter((arg) => arg !== "--embedded-ai");
  const check = appArgs.length === 1 && appArgs[0] === "--check";
  const cargoArgs = check ? ["+nightly", "--version"]
    : ["+nightly", "run", "--locked", "--manifest-path", manifest, ...(embedded ? ["--features", "embedded-ai"] : []), ...(appArgs.length ? ["--", ...appArgs] : [])];
  return { check, cargoArgs };
}

export function launch(args = process.argv.slice(2)) {
  const cargo = resolveCargo();
  if (!cargo) {
    console.error("GPUI 실행에 필요한 cargo를 찾지 못했습니다. Rust 설치 경로와 CARGO_HOME을 확인하세요.");
    process.exitCode = 1;
    return;
  }
  const manifest = fileURLToPath(new URL("../experiments/gpui-workspace/Cargo.toml", import.meta.url));
  const { check, cargoArgs } = buildCargoArgs(manifest, args);
  if (check) console.log(`cargo 실행 경로: ${cargo}`);
  // 기본 Rust 툴체인과 시스템 PATH는 바꾸지 않는다.
  const child = spawn(cargo, cargoArgs, {
    cwd: fileURLToPath(new URL("../", import.meta.url)),
    env: cargoEnvironment(cargo),
    stdio: "inherit",
  });
  child.on("error", (error) => {
    console.error(`GPUI 실험 앱 실행 실패 (${cargo}): ${error.message}`);
    process.exitCode = 1;
  });
  child.on("exit", (code) => { process.exitCode = code ?? 1; });
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) launch();
