import { useState, type ReactNode } from "react";
import {
  defaultWorkspaceLayout, moveWorkspacePanel, parseWorkspaceLayout,
  WORKSPACE_LAYOUT_KEY, type WorkspacePanelId,
} from "../../utils/workspaceLayout";
import "./WorkspaceShell.css";

export interface WorkspacePanelDefinition {
  id: WorkspacePanelId;
  title: string;
  content: ReactNode;
}

const slots = ["왼쪽 위", "오른쪽 위", "왼쪽 아래", "오른쪽 아래"];

export default function WorkspaceShell({ panels }: { panels: readonly WorkspacePanelDefinition[] }) {
  const [layout, setLayout] = useState(() => {
    try { return parseWorkspaceLayout(localStorage.getItem(WORKSPACE_LAYOUT_KEY)); }
    catch { return defaultWorkspaceLayout(); }
  });
  const [saveError, setSaveError] = useState(false);
  const update = (next: typeof layout) => {
    setLayout(next);
    try {
      localStorage.setItem(WORKSPACE_LAYOUT_KEY, JSON.stringify(next));
      setSaveError(false);
    } catch { setSaveError(true); }
  };

  return <div className="workspace-shell">
    <div className="workspace-shell-controls">
      <label>열 비율 <input aria-label="작업 공간 열 비율" type="range" min="25" max="75"
        value={layout.columns} onChange={event => update({ ...layout, columns: Number(event.target.value) })} /></label>
      <label>행 비율 <input aria-label="작업 공간 행 비율" type="range" min="25" max="75"
        value={layout.rows} onChange={event => update({ ...layout, rows: Number(event.target.value) })} /></label>
      <button type="button" onClick={() => update(defaultWorkspaceLayout())}>배치 초기화</button>
      {saveError && <span role="status">배치를 저장하지 못했습니다. 현재 화면에는 적용됩니다.</span>}
    </div>
    <div className="workspace-shell-grid" style={{
      gridTemplateColumns: `minmax(0, ${layout.columns}fr) minmax(0, ${100 - layout.columns}fr)`,
      gridTemplateRows: `minmax(0, ${layout.rows}fr) minmax(0, ${100 - layout.rows}fr)`,
    }}>
      {/* DOM 순서를 고정하고 좌표만 바꿔 터미널과 스트림의 마운트를 유지한다. */}
      {panels.map(panel => {
        const slot = layout.order.indexOf(panel.id);
        return <section key={panel.id} aria-label={panel.title} className="workspace-panel"
          style={{ gridColumn: slot % 2 + 1, gridRow: Math.floor(slot / 2) + 1 }}>
          <header className="workspace-panel-header">
            <h2>{panel.title}</h2>
            <select aria-label={`${panel.title} 위치`} value={slot}
              onChange={event => update(moveWorkspacePanel(layout, panel.id, Number(event.target.value)))}>
              {slots.map((name, index) => <option key={name} value={index}>{name}</option>)}
            </select>
          </header>
          <div className="workspace-panel-content">{panel.content}</div>
        </section>;
      })}
    </div>
  </div>;
}
