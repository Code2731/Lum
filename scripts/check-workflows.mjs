#!/usr/bin/env node
// GitHub Actions 공급망 가드 — 워크플로의 모든 원격 `uses:`가 커밋 SHA로 고정됐는지 검사.
//
// 이동 가능한 태그/브랜치(`@v4`, `@stable` 등)는 태그 탈취·이동 시 임의 코드 실행으로 이어질 수
// 있으므로 40자 커밋 SHA만 허용한다. 로컬 액션(`./...`)과 다이제스트로 고정한 docker 액션은 통과.
// `dtolnay/rust-toolchain`은 SHA로 고정하면 ref 이름에서 툴체인을 추론할 수 없으므로
// `toolchain:` 입력을 명시적으로 받았는지도 함께 확인한다(현재 기본값 stable에 의존하지 않음).
//
// 사용법:
//   npm run check:workflows

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { pathToFileURL } from "node:url";

const FULL_SHA_RE = /^[0-9a-f]{40}$/;
const DOCKER_DIGEST_RE = /@sha256:[0-9a-f]{64}$/;
const USES_LINE_RE = /^(\s*)(?:-\s+)?uses:\s*(.+?)\s*$/;
const RUST_TOOLCHAIN_ACTION = "dtolnay/rust-toolchain";

function unquote(raw) {
  // 인라인 주석(`# v4` 등) 제거 후 따옴표가 있으면 벗긴다.
  const withoutComment = raw.replace(/\s+#.*$/, "").trim();
  if (
    (withoutComment.startsWith('"') && withoutComment.endsWith('"')) ||
    (withoutComment.startsWith("'") && withoutComment.endsWith("'"))
  ) {
    return withoutComment.slice(1, -1).trim();
  }
  return withoutComment;
}

function hasToolchainInput(lines, usesLineIndex, usesColumn) {
  // 같은 스텝 블록 안(다음 `- ` 스텝 이전)에서 `toolchain:` 입력을 찾는다.
  for (let j = usesLineIndex + 1; j < lines.length; j++) {
    const line = lines[j];
    if (line.trim() === "") break;
    const indent = line.length - line.trimStart().length;
    if (indent < usesColumn) break;
    if (indent === usesColumn && /^-\s/.test(line.trimStart())) break;
    if (indent > usesColumn && /^toolchain:\s*\S+/.test(line.trimStart())) return true;
  }
  return false;
}

/**
 * 단일 워크플로 YAML 문자열에서 `uses:` 참조를 검사한다.
 * 반환값은 파일 경로를 제외한 `{ line, value, message }` 목록.
 */
export function analyzeWorkflow(content) {
  const findings = [];
  const lines = content.split(/\r?\n/);

  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    if (/^\s*#/.test(raw)) continue;

    const match = raw.match(USES_LINE_RE);
    if (!match) continue;

    const line = i + 1;
    const value = unquote(match[2]);
    if (!value) {
      findings.push({ line, value, message: "`uses:` 값이 비어 있습니다." });
      continue;
    }

    // 로컬 액션은 저장소 콘텐츠이므로 SHA 고정 대상이 아니다.
    if (value.startsWith("./")) continue;

    // Docker 액션은 태그 대신 sha256 다이제스트로 고정해야 한다.
    if (value.startsWith("docker://")) {
      if (!DOCKER_DIGEST_RE.test(value)) {
        findings.push({
          line,
          value,
          message: "docker 액션은 `@sha256:<64자>` 다이제스트로 고정해야 합니다.",
        });
      }
      continue;
    }

    const at = value.lastIndexOf("@");
    if (at === -1) {
      findings.push({
        line,
        value,
        message: "`<action>@<40자 커밋 SHA>` 형식이어야 합니다.",
      });
      continue;
    }

    const action = value.slice(0, at);
    const ref = value.slice(at + 1);
    if (!FULL_SHA_RE.test(ref)) {
      findings.push({
        line,
        value,
        message: `ref '${ref}'가 40자 커밋 SHA가 아닙니다. 이동 가능한 태그/브랜치 대신 커밋 SHA로 고정하세요.`,
      });
      continue;
    }

    if (action === RUST_TOOLCHAIN_ACTION) {
      const usesColumn = raw.indexOf("uses:");
      if (!hasToolchainInput(lines, i, usesColumn)) {
        findings.push({
          line,
          value,
          message: "SHA 고정 시 `with: toolchain: stable`처럼 툴체인 입력을 명시해야 합니다.",
        });
      }
    }
  }

  return findings;
}

/** `.github/workflows` 아래 모든 워크플로를 검사한다. */
export function checkWorkflows(root = process.cwd()) {
  const workflowsDir = path.join(root, ".github", "workflows");
  if (!fs.existsSync(workflowsDir) || !fs.statSync(workflowsDir).isDirectory()) {
    return {
      workflowCount: 0,
      referenceCount: 0,
      findings: [
        {
          file: ".github/workflows",
          line: 0,
          value: "",
          message: "워크플로 디렉터리를 찾지 못했습니다.",
        },
      ],
    };
  }

  const files = fs
    .readdirSync(workflowsDir)
    .filter((name) => name.endsWith(".yml") || name.endsWith(".yaml"))
    .sort();
  const findings = [];
  let referenceCount = 0;

  for (const file of files) {
    const relativePath = `.github/workflows/${file}`;
    const content = fs.readFileSync(path.join(workflowsDir, file), "utf8");
    referenceCount += content
      .split(/\r?\n/)
      .filter((line) => !/^\s*#/.test(line) && USES_LINE_RE.test(line)).length;
    for (const finding of analyzeWorkflow(content)) {
      findings.push({ file: relativePath, ...finding });
    }
  }

  if (files.length === 0) {
    findings.push({
      file: ".github/workflows",
      line: 0,
      value: "",
      message: "검사할 워크플로 파일이 없습니다.",
    });
  }

  return { workflowCount: files.length, referenceCount, findings };
}

export function main(root = process.cwd()) {
  const result = checkWorkflows(root);
  if (result.findings.length > 0) {
    for (const finding of result.findings) {
      const location = finding.line > 0 ? `${finding.file}:${finding.line}` : finding.file;
      console.error(`[workflow-check] ${location}: ${finding.message} (${finding.value})`);
    }
    console.error(
      `[workflow-check] 워크플로 참조 ${result.referenceCount}개 중 ${result.findings.length}건이 SHA 고정 규칙을 위반했습니다.`,
    );
    process.exit(1);
  }
  console.log(
    `[workflow-check] ${result.workflowCount}개 워크플로, ${result.referenceCount}개 uses 참조 — 모두 40자 커밋 SHA 고정`,
  );
  return result;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
