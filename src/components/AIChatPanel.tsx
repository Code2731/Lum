import React, { useRef, useEffect, useState, useCallback } from "react";
import ReactMarkdown from "react-markdown";
import { Bot, Copy, Settings, User, Trash2, X, Loader2, Send, Play, StopCircle } from "lucide-react";
import { IconButton } from "@/components/ui/icon-button";
import { Textarea } from "@/components/ui/textarea";
import { ActionFlowBar } from "@/components/ui/action-flow-bar";
import type { ChatMessage } from "../hooks/useAIChat";
import { SMALL_ICON_SIZE } from "../constants/ui";
import { isRoutingError } from "../utils/errorMessage";
import { classifyMarkdownHref } from "../utils/markdownLinks";
import { openUrl } from "@tauri-apps/plugin-opener";

interface Props {
  messages: ChatMessage[];
  streaming: boolean;
  error: string | null;
  onSend: (text: string) => void;
  onCancel: () => void;
  onClear: () => void;
  onClose: () => void;
  onExecute: (cmd: string) => void;
  onOpenXllmPanel?: () => void;
}

export interface AIChatFlowSummary {
  primary: string;
  secondary: string;
  detail: string;
}

export function getAIChatFlowSummary(input: {
  messages: ChatMessage[];
  streaming: boolean;
  error: string | null;
}): AIChatFlowSummary {
  if (input.error) {
    return {
      primary: "채팅 오류 확인",
      secondary: "설정 또는 재시도 필요",
      detail: "오류 내용을 읽고 설정 복구 또는 재질문으로 이어갈 수 있습니다.",
    };
  }

  if (input.streaming) {
    return {
      primary: "응답 생성 중",
      secondary: `${input.messages.length}개 메시지`,
      detail: "생성 중인 응답을 기다리거나 필요하면 중단한 뒤 다음 질문으로 이어갈 수 있습니다.",
    };
  }

  if (input.messages.length === 0) {
    return {
      primary: "질문 준비",
      secondary: "대화 시작 전",
      detail: "터미널 문맥에 맞는 질문이나 명령 초안을 먼저 보내 작업 흐름을 시작할 수 있습니다.",
    };
  }

  return {
    primary: "대화 이어가기",
    secondary: `${input.messages.length}개 메시지`,
    detail: "최근 응답을 확인하고 필요한 명령 실행이나 추가 질문으로 바로 이어갈 수 있습니다.",
  };
}

const AIChatPanel: React.FC<Props> = ({
  messages,
  streaming,
  error,
  onSend,
  onCancel,
  onClear,
  onClose,
  onExecute,
  onOpenXllmPanel,
}) => {
  const [input, setInput] = useState("");
  const bottomRef = useRef<HTMLDivElement>(null);
  const chatSummary = getAIChatFlowSummary({ messages, streaming, error });

  useEffect(() => {
    const bottom = bottomRef.current;
    if (bottom && typeof bottom.scrollIntoView === "function") {
      bottom.scrollIntoView({ behavior: "smooth" });
    }
  }, [messages]);

  const handleSubmit = useCallback(() => {
    const text = input.trim();
    if (!text || streaming) return;
    setInput("");
    onSend(text);
  }, [input, streaming, onSend]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  };
  const showRoutingErrorActions = isRoutingError(error);
  const handleCopyError = () => {
    if (!error) return;
    navigator.clipboard?.writeText?.(error).catch(() => {});
  };

  return (
    <div className="flex flex-col flex-1 min-h-0 bg-[#0d1117] border-l border-white/5">
      {/* 헤더 */}
      <div className="flex items-center gap-2 px-3 py-2 border-b border-white/5 shrink-0">
        <Bot size={SMALL_ICON_SIZE} className="text-accent shrink-0" />
        <span className="text-sm font-semibold text-white/80 flex-1">AI Chat</span>
        {messages.length > 0 && (
          <IconButton
            tooltip="대화 초기화"
            confirm={{
              title: "대화 초기화",
              description: `현재 대화의 메시지 ${messages.length}개가 모두 지워집니다.`,
              confirmLabel: "초기화",
            }}
            onClick={onClear}
            className="text-white/25 hover:text-white/60 transition-colors p-0.5 rounded"
          >
            <Trash2 size={11} />
          </IconButton>
        )}
        <button
          onClick={onClose}
          aria-label="AI 채팅 닫기"
          className="text-white/25 hover:text-white/60 transition-colors p-0.5 rounded"
        >
          <X size={11} />
        </button>
      </div>

      <div className="px-3 py-2 border-b border-white/5 bg-white/[0.025] shrink-0">
        <ActionFlowBar
          badges={[chatSummary.primary, chatSummary.secondary, "마지막 실행 연결"]}
          helper={chatSummary.detail}
        />
      </div>

      {/* 에러 배너 */}
      {error && (
        <div className="shrink-0 px-3 py-1.5 bg-red-500/10 border-b border-red-500/20 text-xs text-red-400 leading-relaxed">
          <div className="flex items-start justify-between gap-2">
            <div className="whitespace-pre-wrap break-all flex-1">{error}</div>
            <div className="flex items-center gap-1">
              {showRoutingErrorActions && onOpenXllmPanel && (
                <IconButton
                  tooltip="xLLM/모델 설정 열기"
                  onClick={onOpenXllmPanel}
                  className="p-1 rounded text-red-200/85 hover:text-red-100 hover:bg-red-500/20 transition-colors"
                >
                  <Settings size={12} />
                </IconButton>
              )}
              <IconButton
                tooltip="오류 텍스트 복사"
                onClick={handleCopyError}
                className="p-1 rounded text-red-200/85 hover:text-red-100 hover:bg-red-500/20 transition-colors"
              >
                <Copy size={12} />
              </IconButton>
            </div>
          </div>
        </div>
      )}

      {/* 메시지 목록 */}
      <div aria-live="polite" className="flex-1 overflow-y-auto px-3 py-2 space-y-3 min-h-0">
        {messages.length === 0 && (
          <div className="flex flex-col items-center justify-center h-full gap-2 text-white/20 py-12">
            <Bot size={28} />
            <div className="w-full max-w-md rounded-xl border border-white/10 bg-white/[0.03] px-3 py-2 text-left">
              <ActionFlowBar
                badges={["현재 컨텍스트", "질문·명령 정리", "터미널 작업 연결"]}
                helper="현재 터미널 상태를 바탕으로 질문하거나 명령 초안을 만들고, 필요하면 바로 실행 단계로 넘길 수 있습니다."
              />
            </div>
            <p className="text-sm text-center leading-relaxed">
              터미널 컨텍스트를 인식합니다.
              <br />
              질문이나 명령어 작성을 도와드립니다.
            </p>
            <div className="text-xs text-white/15 space-y-0.5 mt-1 text-center">
              <p># 자연어 → 명령어 변환 (터미널)</p>
              <p>? 명령어 설명 (터미널)</p>
              <p>&gt;&gt; 에이전트 태스크 (터미널)</p>
              <p>git 관련 질문 → 자동으로 상태 파악</p>
            </div>
          </div>
        )}

        {messages.map((msg) => (
          <MessageBubble key={msg.id} msg={msg} onExecute={msg.role === "assistant" ? onExecute : undefined} />
        ))}

        {streaming && messages[messages.length - 1]?.role === "assistant" &&
          messages[messages.length - 1]?.content === "" && (
            <div className="flex items-center gap-1.5 text-white/30">
              <Loader2 size={11} className="animate-spin" />
              <span className="text-xs">응답 생성 중…</span>
            </div>
          )}

        <div ref={bottomRef} />
      </div>

      {/* 입력 영역 */}
      <div className="shrink-0 border-t border-white/5 p-2">
        <div className="mb-2 rounded-lg border border-white/8 bg-white/[0.03] px-2.5 py-2">
          <ActionFlowBar
            badges={streaming ? ["응답 생성 중", "중단 가능", "다음 질문 준비"] : ["입력 준비", "Enter 전송", "실행 가능한 응답 대기"]}
            helper={
              streaming
                ? "생성이 길어지면 중단하고, 응답을 확인한 뒤 다음 질문으로 바로 이어갈 수 있습니다."
                : "질문을 정리해 Enter로 보내고, 응답에서 필요한 명령만 골라 다음 작업으로 연결합니다."
            }
          />
        </div>
        <div className="flex items-end gap-1.5 bg-white/5 rounded-lg border border-white/8 px-2.5 py-1.5">
          <Textarea
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            disabled={streaming}
            rows={1}
            placeholder="질문하세요… (Enter 전송 · Shift+Enter 줄바꿈)"
            className="flex-1 bg-transparent border-none px-0 py-0 text-sm text-white/80 placeholder-white/20 leading-relaxed max-h-24 disabled:opacity-40"
            style={{ fieldSizing: "content" } as React.CSSProperties}
          />
          {streaming ? (
            <IconButton tooltip="응답 중단" onClick={onCancel}
              className="shrink-0 p-1 rounded text-red-400 hover:text-red-300 transition-colors">
              <StopCircle size={SMALL_ICON_SIZE} />
            </IconButton>
          ) : (
            <button
              onClick={handleSubmit}
              disabled={!input.trim()}
              className="shrink-0 p-1 rounded text-accent hover:text-accent/80 disabled:opacity-30 transition-colors"
            >
              <Send size={SMALL_ICON_SIZE} />
            </button>
          )}
        </div>
        <p className="text-xs text-white/15 text-center mt-1">
          Enter 전송 · Shift+Enter 줄바꿈 · Esc 로 닫기
        </p>
      </div>
    </div>
  );
};

type MermaidEdge = {
  from: string;
  to: string;
  label?: string;
  arrow: string;
};

const parseMermaidEdges = (code: string): MermaidEdge[] => {
  const edges: MermaidEdge[] = [];
  const seen = new Set<string>();
  const arrowTokens = [
    "-->>",
    "<-->",
    "<->",
    "<-.->",
    "-.->",
    "==>",
    "<==",
    "o--o",
    "x--x",
    "x--o",
    "o--x",
    "<-x",
    "x<-",
    "<-o",
    "o<-",
    "<x--x",
    "<x--o",
    "<o--x",
    "<o--o",
    "x--",
    "--x",
    "o--",
    "--o",
    "<--x",
    "<x--",
    "<--o",
    "<o--",
    "-->",
    "---",
    "<--",
    "->",
    "<-",
  ];
  const lines = code.split("\n").map((l) => l.trim()).filter(Boolean);

  const escapeRegex = (value: string) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const stripComment = (line: string) => {
    let inSingle = false;
    let inDouble = false;
    let inLabel = false;
    let escaped = false;

    for (let i = 0; i < line.length - 1; i += 1) {
      const ch = line[i];
      const next = line[i + 1];

      if (escaped) {
        escaped = false;
        continue;
      }

      if (ch === "\\") {
        escaped = true;
        continue;
      }

      if (!inDouble && ch === "'") {
        inSingle = !inSingle;
        continue;
      }
      if (!inSingle && ch === "\"") {
        inDouble = !inDouble;
        continue;
      }

      if (!inSingle && !inDouble) {
        if (ch === "|") {
          inLabel = !inLabel;
          continue;
        }

        if (ch === "%" && next === "%" && !inLabel) {
          const after = i + 2 < line.length ? line[i + 2] : "";
          const hasTrailingSpace = i + 2 >= line.length || /\s/.test(after);
          if (!hasTrailingSpace) {
            continue;
          }
          return line.slice(0, i).trimEnd();
        }
      }
    }

    return line;
  };

  for (const line of lines) {
    const trimmed = stripComment(line).trim();
    if (!trimmed || trimmed.startsWith("%%")) {
      continue;
    }

    let from = "";
    let to = "";
    let label: string | undefined;
    let arrow = "";

    const parseLabelAndTo = (text: string): { to: string; label?: string } => {
      const trimmedText = text.trim();
      if (!trimmedText.startsWith("|")) {
        return { to: trimmedText };
      }

      let i = 1;
      const labelChars: string[] = [];
      let escaped = false;

      for (; i < trimmedText.length; i += 1) {
        const ch = trimmedText[i];
        if (escaped) {
          if (ch === "\\") {
            labelChars.push("\\");
          } else if (ch === "|") {
            labelChars.push("|");
          } else {
            labelChars.push(ch);
          }
          escaped = false;
          continue;
        }

        if (ch === "\\") {
          escaped = true;
          continue;
        }

        if (ch === "|") {
          return {
            label: labelChars.join("").trim(),
            to: trimmedText.slice(i + 1).trim(),
          };
        }

        labelChars.push(ch);
      }

      return { to: trimmedText };
    };

    for (const candidate of arrowTokens) {
      const pattern = new RegExp(
        `^(.*?)\\s*${escapeRegex(candidate)}\\s*(.*)$`,
      );
      const match = pattern.exec(trimmed);
      if (!match) continue;

      from = match[1].trim();
      const parsed = parseLabelAndTo(match[2] ?? "");
      to = parsed.to;
      label = parsed.label && parsed.label.length > 0 ? parsed.label : undefined;
      arrow = candidate;
      break;
    }

    if (!from || !to || !arrow) continue;

    const key = `${from}|${arrow}|${label ?? ""}|${to}`;
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);

    edges.push({
      from,
      to,
      label: label,
      arrow,
    });
  }

  return edges;
};

const MermaidCodeBlock: React.FC<{ code: string }> = ({ code }) => {
  const raw = code.trim();
  const edges = parseMermaidEdges(raw);

  if (edges.length === 0) {
    return (
      <pre className="mt-1.5 mb-1.5 p-2 rounded-md bg-white/5 border border-white/8 overflow-x-auto font-mono text-white/70 text-xs">
        <code>{raw}</code>
      </pre>
    );
  }

  return (
    <div className="mt-1.5 mb-1.5 rounded-md border border-white/8 bg-white/5 p-2 overflow-x-auto">
      <div className="text-xs text-cyan-200 mb-1">Mermaid 텍스트 다이어그램</div>
      <ul className="pl-4 list-disc space-y-0.5 text-xs text-white/75">
        {edges.map((edge) => (
          <li key={`${edge.from}-${edge.to}-${edge.arrow}-${edge.label ?? ""}`}>
            {edge.from} {edge.arrow} {edge.to}
            {edge.label ? <span className="text-white/60">{` (${edge.label})`}</span> : null}
          </li>
        ))}
      </ul>
    </div>
  );
};

// ─── 실행 버튼이 붙은 코드블록 ──────────────────────────────────

export const SHELL_LANGS = new Set(["bash", "sh", "shell", "zsh", "fish", "powershell", "ps1", ""]);

export const ExecCodeBlock: React.FC<{ code: string; lang: string; onExecute: (cmd: string) => void }> = ({
  code, lang, onExecute,
}) => {
  const [ran, setRan] = useState(false);

  const handleRun = () => {
    onExecute(code.trimEnd());
    setRan(true);
    setTimeout(() => setRan(false), 2000);
  };

  return (
    <div className="relative mt-1.5 mb-1.5 group">
      <pre className="p-2 pr-16 rounded-md bg-white/5 border border-white/8 overflow-x-auto text-xs font-mono text-white/60">
        <code>{code}</code>
      </pre>
      <IconButton
        tooltip="터미널에서 실행"
        onClick={handleRun}
        className={`absolute top-1.5 right-1.5 flex items-center gap-1 px-1.5 py-0.5 rounded text-xs font-medium transition-colors ${
          ran
            ? "bg-green-500/20 text-green-400"
            : "bg-white/8 hover:bg-accent/20 text-white/40 hover:text-accent"
        }`}
      >
        <Play size={8} />
        {ran ? "전송됨" : "실행"}
      </IconButton>
      {lang && <span className="absolute bottom-1.5 right-1.5 text-xs text-white/20 font-mono">{lang}</span>}
    </div>
  );
};

// ─── 메시지 버블 ────────────────────────────────────────────────

export const MessageBubble: React.FC<{
  msg: ChatMessage;
  onExecute?: (cmd: string) => void;
  compact?: boolean;
}> = ({ msg, onExecute, compact = true }) => {
  const isUser = msg.role === "user";

  // compact: sidebar용 11px, non-compact: 스트림용 14px
  const bodyText = compact ? "text-xs" : "text-sm";
  const codeText = compact ? "text-xs" : "text-sm";
  const inlineCodeText = compact ? "text-xs" : "text-sm";
  const iconSize = compact ? 11 : 14;

  if (isUser) {
    // Warp 스타일 — 좌측 정렬, 테두리/배경 없이 아이콘 + 텍스트만
    return (
      <div className="flex items-start gap-1.5">
        <div className="shrink-0 mt-0.5 text-accent/60">
          <User size={iconSize} />
        </div>
        <div className={`max-w-[90%] ${bodyText} text-white/85 leading-relaxed whitespace-pre-wrap break-words min-w-0`}>
          {msg.content}
        </div>
      </div>
    );
  }

  return (
    <div className="flex items-start gap-1.5">
      <div className="shrink-0 mt-0.5 text-accent/60">
        <Bot size={iconSize} />
      </div>
      <div className={`max-w-[90%] ${bodyText} text-white/80 leading-relaxed min-w-0`}>
        {msg.content ? (
          <ReactMarkdown
            components={{
              code: ({ children, className }) => {
                const lang = (className ?? "").replace("language-", "");
                const isBlock = !!className?.startsWith("language-") || false;
                const codeStr = String(children).replace(/\n$/, "");

                if (isBlock && onExecute && SHELL_LANGS.has(lang)) {
                  return <ExecCodeBlock code={codeStr} lang={lang} onExecute={onExecute} />;
                }

                if (isBlock && lang === "mermaid") {
                  return <MermaidCodeBlock code={codeStr} />;
                }

                if (isBlock) {
                  return (
                    <pre className={`mt-1.5 mb-1.5 p-2 rounded-md bg-white/5 border border-white/8 overflow-x-auto font-mono text-white/70 ${codeText}`}>
                      <code>{codeStr}</code>
                    </pre>
                  );
                }

                return (
                  <code className={`px-1 py-0.5 rounded bg-white/8 font-mono text-accent/80 ${inlineCodeText}`}>
                    {children}
                  </code>
                );
              },
              p: ({ children }) => <p className="mb-1.5 last:mb-0">{children}</p>,
              ul: ({ children }) => <ul className="pl-4 space-y-0.5 list-disc marker:text-white/30">{children}</ul>,
              ol: ({ children }) => <ol className="pl-4 space-y-0.5 list-decimal marker:text-white/30">{children}</ol>,
              li: ({ children }) => <li className="leading-relaxed">{children}</li>,
              h1: ({ children }) => <h1 className={`font-semibold mt-2 mb-1 ${compact ? "text-xs" : "text-base"}`}>{children}</h1>,
              h2: ({ children }) => <h2 className={`font-semibold mt-2 mb-1 ${compact ? "text-xs" : "text-base"}`}>{children}</h2>,
              h3: ({ children }) => <h3 className="font-semibold mt-1.5 mb-0.5 text-sm">{children}</h3>,
              a: ({ href, children }) => {
                // AI 응답의 링크도 http(s)/mailto만 클릭 가능 — javascript:/file:/data: 차단.
                const kind = classifyMarkdownHref(href);
                if (kind === "unsafe") {
                  return <span>{children}</span>;
                }
                const isExternal = kind === "external";
                return (
                  <a
                    href={href}
                    className="text-accent underline underline-offset-2 hover:text-white"
                    target={isExternal ? "_blank" : undefined}
                    rel={isExternal ? "noopener noreferrer" : undefined}
                    onClick={
                      isExternal
                        ? (event) => {
                            // 외부 링크는 웹뷰 내 이동 대신 스코프 제한된 openUrl로 시스템 브라우저에 맡긴다.
                            event.preventDefault();
                            if (href) openUrl(href).catch(() => {});
                          }
                        : undefined
                    }
                  >
                    {children}
                  </a>
                );
              },
            }}
          >
            {msg.content}
          </ReactMarkdown>
        ) : (
          <span className="opacity-0">​</span>
        )}
      </div>
    </div>
  );
};

export default AIChatPanel;
