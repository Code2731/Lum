#!/usr/bin/env node
// Rust 의존성 보안 감사 — 기본 빌드(--no-default-features) 그래프만 게이트로 검사.
//
// Cargo.lock에는 optional 기능(embedded-ai, local-ai 등)의 의존성까지 모두 기록되므로
// `cargo-audit`만 그대로 돌리면 현재 빌드에서 컴파일되지 않는 크레이트의 advisory까지
// 실패로 잡힌다. 이 스크립트는 `cargo tree --no-default-features`에 실제로 포함된
// 패키지의 advisory만 걸러 기준선(audit-baseline.json)과 비교한다.
//   - 기준선에 없는 새 advisory → 실패
//   - 기준선에 있는 기존 advisory → 통과(사유는 baseline 파일에 기록)
//
// 사용법:
//   npm run audit:rust
//   CARGO_AUDIT_BIN=/path/to/cargo-audit npm run audit:rust

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = process.cwd();
const manifestPath = path.join(root, "src-tauri", "Cargo.toml");
const lockPath = path.join(root, "src-tauri", "Cargo.lock");
const baselinePath = path.join(root, "src-tauri", "audit-baseline.json");

function fail(message) {
  console.error(`[rust-audit] ${message}`);
  process.exit(1);
}

function parseTreePackages(output) {
  const packages = new Set();
  for (const rawLine of output.replace(/\x1b\[[0-9;]*m/g, "").split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = line.match(/^(\S+) v(\S+?)(?: \(\*\))?$/);
    if (match) packages.add(`${match[1]}@${match[2]}`);
  }
  return packages;
}

function loadBaseline() {
  if (!fs.existsSync(baselinePath)) return { allowed: [] };
  try {
    return JSON.parse(fs.readFileSync(baselinePath, "utf8"));
  } catch (error) {
    fail(`기준선 파일을 읽을 수 없습니다: ${baselinePath} (${error.message})`);
  }
}

const treeResult = spawnSync(
  "cargo",
  [
    "tree",
    "--manifest-path",
    manifestPath,
    "--no-default-features",
    "--prefix",
    "none",
    "--format",
    "{p}",
  ],
  {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
    env: { ...process.env, CARGO_TERM_COLOR: "never" },
  },
);
if (treeResult.status !== 0) {
  fail(`cargo tree 실패: ${(treeResult.stderr || "").trim().slice(0, 500)}`);
}
const defaultPackages = parseTreePackages(treeResult.stdout || "");
if (defaultPackages.size === 0) {
  fail("cargo tree에서 패키지 목록을 얻지 못했습니다.");
}

const auditBin = process.env.CARGO_AUDIT_BIN || "cargo-audit";
const auditResult = spawnSync(auditBin, ["audit", "--file", lockPath, "--json"], {
  cwd: root,
  encoding: "utf8",
  maxBuffer: 64 * 1024 * 1024,
});

let report;
try {
  // cargo-audit는 advisory가 있으면 exit code 1을 반환하지만 stdout에 JSON을 출력한다.
  report = JSON.parse(auditResult.stdout || "");
} catch {
  const detail = (auditResult.stderr || auditResult.error?.message || "").trim().slice(0, 500);
  fail(`cargo-audit 실행/파싱 실패: ${detail || "출력 없음"}`);
}

const vulnerabilities =
  report?.vulnerabilities?.list?.map((entry) => ({
    id: entry.advisory.id,
    package: entry.package.name,
    version: entry.package.version,
    title: entry.advisory.title,
  })) ?? [];

const unique = new Map();
for (const vuln of vulnerabilities) {
  const key = `${vuln.id}|${vuln.package}@${vuln.version}`;
  if (!unique.has(key)) unique.set(key, vuln);
}

const inDefaultGraph = [...unique.values()].filter((vuln) =>
  defaultPackages.has(`${vuln.package}@${vuln.version}`),
);

const baseline = loadBaseline();
const allowedKeys = new Set(
  (baseline.allowed ?? []).map((entry) => `${entry.id}|${entry.package}@${entry.version}`),
);
const usedAllowed = new Set();
const unexpected = [];
for (const vuln of inDefaultGraph) {
  const key = `${vuln.id}|${vuln.package}@${vuln.version}`;
  if (allowedKeys.has(key)) usedAllowed.add(key);
  else unexpected.push(vuln);
}

if (unexpected.length > 0) {
  console.error(
    `[rust-audit] 기본 빌드 그래프에서 새 advisory ${unexpected.length}건이 발견되었습니다.`,
  );
  for (const vuln of unexpected.sort((a, b) => a.package.localeCompare(b.package))) {
    console.error(
      `  - ${vuln.package}@${vuln.version} ${vuln.id}: ${vuln.title}`,
    );
  }
  console.error(
    "[rust-audit] 의존성을 업데이트하거나, 불가피하면 사유와 함께 src-tauri/audit-baseline.json에 등록하세요.",
  );
  process.exit(1);
}

const unusedAllowed = [...allowedKeys].filter((key) => !usedAllowed.has(key));
console.log(
  `[rust-audit] 기본 빌드 그래프 ${defaultPackages.size}개 패키지 검사 완료 — 새 advisory 0건 (기준선 허용 ${usedAllowed.size}건)`,
);
if (unusedAllowed.length > 0) {
  console.log(
    `[rust-audit] 기준선에서 제거 가능한 항목 ${unusedAllowed.length}건: ${unusedAllowed.join(", ")}`,
  );
}
