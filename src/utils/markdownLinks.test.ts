import { describe, expect, it } from "vitest";
import { classifyMarkdownHref } from "./markdownLinks";

describe("classifyMarkdownHref", () => {
  it("http/https 링크는 external로 분류한다", () => {
    expect(classifyMarkdownHref("https://example.com/docs")).toBe("external");
    expect(classifyMarkdownHref("http://localhost:1420")).toBe("external");
    expect(classifyMarkdownHref("HTTPS://EXAMPLE.COM")).toBe("external");
  });

  it("mailto 링크는 mailto로 분류한다", () => {
    expect(classifyMarkdownHref("mailto:user@example.com")).toBe("mailto");
  });

  it("위험 스킴과 상대/빈 링크는 unsafe로 분류한다", () => {
    for (const href of [
      undefined,
      null,
      "",
      "   ",
      "javascript:alert(1)",
      "JavaScript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "file:///etc/passwd",
      "vbscript:msgbox(1)",
      "//evil.example.com",
      "/relative/path.md",
      "docs/readme.md",
      "java\tscript:alert(1)",
      "https://example.com\njavascript:alert(1)",
    ]) {
      expect(classifyMarkdownHref(href), String(href)).toBe("unsafe");
    }
  });
});
