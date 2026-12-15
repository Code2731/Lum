/**
 * Markdown 링크 href 안전성 판정.
 * AI 응답·문서 Markdown에 포함된 링크가 javascript:, data:, file: 같은
 * 위험 스킴으로 렌더링되지 않도록 http(s)/mailto만 클릭 가능하게 허용한다.
 */
export type MarkdownHrefKind = "external" | "mailto" | "unsafe";

export function classifyMarkdownHref(href: string | null | undefined): MarkdownHrefKind {
  const trimmed = (href ?? "").trim();
  if (!trimmed) return "unsafe";
  // 개행/탭 등 제어문자로 스킴 검사를 우회하지 못하게 차단.
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return "unsafe";
  if (/^https?:\/\//i.test(trimmed)) return "external";
  if (/^mailto:/i.test(trimmed)) return "mailto";
  return "unsafe";
}
