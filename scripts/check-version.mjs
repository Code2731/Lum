#!/usr/bin/env node
// 릴리스 버전 정합성 검사 — package.json / tauri.conf.json / Cargo.toml.
// 세 곳이 다르면 빌드 산출물과 태그가 어긋나므로 CI/릴리스에서 실패시킨다.
//
// 사용법:
//   node scripts/check-version.mjs
//   node scripts/check-version.mjs --tag v0.4.1   # 태그와 버전 일치까지 검사

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = process.cwd();
const failures = [];

function readJson(relativePath) {
  return JSON.parse(fs.readFileSync(path.join(root, relativePath), "utf8"));
}

function readCargoPackageVersion(relativePath) {
  const lines = fs
    .readFileSync(path.join(root, relativePath), "utf8")
    .split(/\r?\n/);
  let inPackage = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed.startsWith("[")) {
      inPackage = trimmed === "[package]";
      continue;
    }
    if (!inPackage) continue;
    const match = trimmed.match(/^version\s*=\s*"([^"]+)"/);
    if (match) return match[1];
  }
  return null;
}

const pkgVersion = readJson("package.json").version;
const tauriVersion = readJson("src-tauri/tauri.conf.json").version;
const cargoVersion = readCargoPackageVersion("src-tauri/Cargo.toml");

for (const [label, version] of [
  ["package.json", pkgVersion],
  ["src-tauri/tauri.conf.json", tauriVersion],
  ["src-tauri/Cargo.toml [package]", cargoVersion],
]) {
  if (!version) failures.push(`${label}에서 version을 찾지 못했습니다.`);
}

const versions = [pkgVersion, tauriVersion, cargoVersion].filter(Boolean);
const unique = new Set(versions);
if (unique.size > 1) {
  failures.push(
    `버전이 서로 다릅니다: package.json=${pkgVersion}, tauri.conf.json=${tauriVersion}, Cargo.toml=${cargoVersion}`,
  );
}

const tagIndex = process.argv.indexOf("--tag");
if (tagIndex !== -1) {
  const rawTag = process.argv[tagIndex + 1];
  if (!rawTag) {
    failures.push("--tag 뒤에 릴리스 태그가 필요합니다. 예: --tag v0.4.1");
  } else {
    const normalized = rawTag.replace(/^v/, "");
    if (normalized !== pkgVersion) {
      failures.push(
        `릴리스 태그 '${rawTag}'가 앱 버전 '${pkgVersion}'과 일치하지 않습니다.`,
      );
    }
  }
}

if (failures.length > 0) {
  for (const failure of failures) console.error(`[version-check] ${failure}`);
  process.exit(1);
}

const tagNote = tagIndex !== -1 ? `, tag=${process.argv[tagIndex + 1]}` : "";
console.log(
  `[version-check] package.json / tauri.conf.json / Cargo.toml = ${pkgVersion}${tagNote}`,
);
