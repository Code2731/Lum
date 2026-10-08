import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import TerminalPane from "../TerminalPane";
import AIBlockStream from "../AIBlockStream";
import { TooltipProvider } from "../ui/tooltip";
import { ErrorBoundary } from "../ErrorBoundary";
import { useAIChat } from "../../hooks/useAIChat";
import WorkspaceShell, { type WorkspacePanelDefinition } from "./WorkspaceShell";

export default function WorkspaceLab() {
  const [session] = useState(() => crypto.randomUUID());
  const ids = useRef([`workspace-lab-${session}-a`, `workspace-lab-${session}-b`]);
  const [cwd, setCwd] = useState("");
  const [model, setModel] = useState("");
  const [input, setInput] = useState("");
  const [outputChars, setOutputChars] = useState(0);
  const context = useCallback(() => cwd ? `CWD: ${cwd}` : "", [cwd]);
  const ai = useAIChat(model, context);
  const writes = useRef(new Map<string, (data: string) => void>());
  const terminalIds = ids.current;

  useEffect(() => () => {
    for (const id of terminalIds) void invoke("close_pty", { id }).catch(() => {});
  }, [terminalIds]);

  const panels: WorkspacePanelDefinition[] = [
    ...(["terminal-a", "terminal-b"] as const).map((id, index) => ({
      id, title: `터미널 ${index + 1}`,
      content: <ErrorBoundary label="터미널 실험">
        <TerminalPane id={terminalIds[index]} model={model}
          onCwdChange={setCwd} onReady={write => writes.current.set(id, write)}
          onOutput={data => setOutputChars(count => count + data.length)}
          onAskAI={question => { void ai.sendMessage(question); }} />
      </ErrorBoundary>,
    })),
    { id: "ai", title: "AI 대화", content: <>
      <div className="flex-1 min-h-0 overflow-auto">
        {ai.messages.length === 0 && <p className="p-3 text-sm text-white/60">기존 AI 라우팅으로 실제 응답을 받습니다. 응답 중 패널 위치와 크기를 변경해 보세요.</p>}
        <AIBlockStream messages={ai.messages} streaming={ai.streaming} error={ai.error}
          onClear={ai.clear} onCancel={ai.cancel}
          onExecute={command => writes.current.get("terminal-a")?.(`${command}\r`)} />
      </div>
      <form className="flex gap-2 border-t border-white/10 p-2" onSubmit={event => {
        event.preventDefault();
        if (!input.trim() || ai.streaming) return;
        void ai.sendMessage(input); setInput("");
      }}>
        <input aria-label="AI 질문" value={input} onChange={event => setInput(event.target.value)}
          className="min-w-0 flex-1 rounded bg-white/5 px-2 text-sm focus-visible:ring-1 focus-visible:ring-ring" />
        <button disabled={ai.streaming || !input.trim()} className="text-sm disabled:opacity-40">보내기</button>
      </form>
    </> },
    { id: "inspector", title: "실험 인스펙터", content: <div className="space-y-3 overflow-auto p-3 text-sm">
      <p>경로: {cwd || "터미널에서 경로를 확인하는 중"}</p>
      <p>수신한 터미널 문자: {outputChars.toLocaleString()}</p>
      <p>AI 상태: {ai.streaming ? "응답 중" : "대기"}</p>
      <label className="block">모델 이름 (비우면 기본 라우팅)
        <input aria-label="실험 AI 모델" value={model} onChange={event => setModel(event.target.value)}
          className="mt-1 w-full rounded bg-white/5 p-2 focus-visible:ring-1 focus-visible:ring-ring" />
      </label>
      <p className="text-white/60">위치 선택은 대상 패널과 자리를 교환합니다. 배치 초기화와 새로고침으로 저장·복원을 확인할 수 있습니다.</p>
    </div> },
  ];
  return <TooltipProvider><div className="flex h-screen min-w-0 flex-col bg-[#0a0f16] text-white/85">
    <header className="flex items-center justify-between gap-3 border-b border-white/10 px-4 py-3">
      <div><h1 className="text-sm font-semibold">LUM 작업 공간 실험</h1>
        <p className="text-xs text-white/50">터미널 2개 · AI 스트림 · 공통 패널 프레임</p></div>
      <a href={window.location.pathname} className="text-sm text-accent focus-visible:ring-1 focus-visible:ring-ring">메인 화면</a>
    </header>
    <WorkspaceShell panels={panels} />
  </div></TooltipProvider>;
}
