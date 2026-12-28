import { describe, expect, it } from "vitest";
import { analyzeWorkflow, checkWorkflows } from "./check-workflows.mjs";

const SHA = "11d5960a326750d5838078e36cf38b85af677262";

describe("check-workflows analyzeWorkflow", () => {
  it("40자 커밋 SHA로 고정된 uses는 통과한다", () => {
    const content = `steps:
  - uses: actions/checkout@${SHA} # v4
  - uses: "actions/setup-node@${SHA}"
`;
    expect(analyzeWorkflow(content)).toEqual([]);
  });

  it("이동 태그/브랜치/short SHA는 위반으로 잡는다", () => {
    const content = `steps:
  - uses: actions/checkout@v4
  - uses: dtolnay/rust-toolchain@stable
  - uses: actions/setup-node@${SHA.slice(0, 7)}
`;
    const findings = analyzeWorkflow(content);
    expect(findings.map((finding) => finding.line)).toEqual([2, 3, 4]);
    expect(findings.every((finding) => finding.message.includes("커밋 SHA"))).toBe(true);
  });

  it("주석 처리된 uses는 무시한다", () => {
    const content = `steps:
  # - uses: actions/checkout@v4
  - uses: actions/checkout@${SHA}
`;
    expect(analyzeWorkflow(content)).toEqual([]);
  });

  it("로컬 액션과 sha256 다이제스트 docker 액션은 통과하고 태그 docker 액션은 거부한다", () => {
    const digest = "a".repeat(64);
    const allowed = `steps:
  - uses: ./.github/actions/local
  - uses: docker://ghcr.io/acme/tool@sha256:${digest}
`;
    expect(analyzeWorkflow(allowed)).toEqual([]);

    const rejected = `steps:
  - uses: docker://ghcr.io/acme/tool:latest
`;
    expect(analyzeWorkflow(rejected)).toHaveLength(1);
  });

  it("rust-toolchain은 SHA 고정과 명시적 toolchain 입력을 모두 요구한다", () => {
    const explicit = `steps:
  - name: Setup Rust
    uses: dtolnay/rust-toolchain@${SHA}
    with:
      toolchain: stable
      components: rustfmt, clippy
  - uses: dtolnay/rust-toolchain@${SHA}
    with:
      toolchain: stable
`;
    expect(analyzeWorkflow(explicit)).toEqual([]);

    const implicit = `steps:
  - name: Setup Rust
    uses: dtolnay/rust-toolchain@${SHA}
    with:
      components: rustfmt, clippy
`;
    const findings = analyzeWorkflow(implicit);
    expect(findings).toHaveLength(1);
    expect(findings[0].message).toContain("toolchain");
  });

  it("저장소의 실제 워크플로가 모두 SHA 고정 규칙을 지킨다", () => {
    const result = checkWorkflows(process.cwd());
    expect(result.findings).toEqual([]);
    expect(result.workflowCount).toBeGreaterThanOrEqual(3);
    expect(result.referenceCount).toBeGreaterThanOrEqual(15);
  });
});
