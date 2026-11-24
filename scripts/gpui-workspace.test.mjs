import assert from "node:assert/strict";
import test from "node:test";
import { buildCargoArgs, cargoEnvironment, resolveCargo } from "./gpui-workspace.mjs";

test("내장 기능 옵션은 Cargo에 전달하고 앱 옵션은 분리한다", () => {
  assert.deepEqual(buildCargoArgs("workspace/Cargo.toml", ["--embedded-ai", "--smoke-test"]), {
    check: false,
    cargoArgs: ["+nightly", "run", "--locked", "--manifest-path", "workspace/Cargo.toml", "--features", "embedded-ai", "--", "--smoke-test"],
  });
  assert.deepEqual(buildCargoArgs("workspace/Cargo.toml", ["--check"]), { check: true, cargoArgs: ["+nightly", "--version"] });
  assert.deepEqual(buildCargoArgs("workspace/Cargo.toml", ["--embedded-ai", "--powershell-integration"]), {
    check: false,
    cargoArgs: ["+nightly", "run", "--locked", "--manifest-path", "workspace/Cargo.toml", "--features", "embedded-ai", "--", "--powershell-integration"],
  });
});

test("PATH가 없어도 기본 Rust 설치 경로를 찾는다", () => {
  const cargo = "C:\\Users\\USER\\.cargo\\bin\\cargo.exe";
  assert.equal(resolveCargo({ env: {}, platform: "win32", home: "C:\\Users\\USER", exists: (candidate) => candidate === cargo }), cargo);
});

test("CARGO_HOME과 공백이 있는 PATH를 지원한다", () => {
  const custom = "D:\\Rust Tools\\bin\\cargo.exe";
  assert.equal(resolveCargo({ env: { CARGO_HOME: "D:\\Rust Tools", Path: "C:\\Other" }, platform: "win32", home: "C:\\User", exists: (candidate) => candidate === custom }), custom);
  assert.equal(resolveCargo({ env: { Path: '"D:\\Rust Tools\\bin"' }, platform: "win32", home: "C:\\User", exists: (candidate) => candidate === custom }), custom);
});

test("Rust가 없으면 명확하게 실패한다", () => {
  assert.equal(resolveCargo({ env: { PATH: "relative-dir" }, platform: "win32", home: "C:\\User", exists: () => false }), null);
});

test("Unix cargo 경로를 지원한다", () => {
  assert.equal(resolveCargo({ env: { PATH: "/usr/bin:/opt/rust/bin" }, platform: "linux", home: "/home/user", exists: (candidate) => candidate === "/opt/rust/bin/cargo" }), "/opt/rust/bin/cargo");
});

test("자식 프로세스 PATH만 보완하고 원본 환경은 보존한다", () => {
  const env = { Path: "C:\\Windows", PATH: "D:\\Tools", OTHER: "value" };
  const result = cargoEnvironment("C:\\Rust\\bin\\cargo.exe", env, "win32");
  assert.equal(result.PATH, "C:\\Rust\\bin;D:\\Tools");
  assert.equal(result.Path, undefined);
  assert.equal(result.OTHER, "value");
  assert.equal(env.Path, "C:\\Windows");
});
