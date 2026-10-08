import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const manifest = fileURLToPath(new URL("../experiments/gpui-workspace/Cargo.toml", import.meta.url));
// 기본 Rust 툴체인을 바꾸지 않고 실험 앱에만 nightly를 사용한다.
const child = spawn("cargo", ["+nightly", "run", "--locked", "--manifest-path", manifest], {
  stdio: "inherit",
});
child.on("error", (error) => {
  console.error(`GPUI 실험 앱 실행 실패: ${error.message}`);
  process.exitCode = 1;
});
child.on("exit", (code) => { process.exitCode = code ?? 1; });
