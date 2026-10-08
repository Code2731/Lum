export const WORKSPACE_PANEL_IDS = ["terminal-a", "terminal-b", "ai", "inspector"] as const;
export type WorkspacePanelId = typeof WORKSPACE_PANEL_IDS[number];

export interface WorkspaceLayout {
  version: 1;
  order: WorkspacePanelId[];
  columns: number;
  rows: number;
}

export const WORKSPACE_LAYOUT_KEY = "lum.workspace-lab.layout.v1";
export const defaultWorkspaceLayout = (): WorkspaceLayout => ({
  version: 1,
  order: [...WORKSPACE_PANEL_IDS],
  columns: 55,
  rows: 60,
});

export function parseWorkspaceLayout(raw: string | null): WorkspaceLayout {
  try {
    const data = JSON.parse(raw ?? "null");
    if (data?.version !== 1 || !Array.isArray(data.order)
      || data.order.length !== WORKSPACE_PANEL_IDS.length
      || new Set(data.order).size !== WORKSPACE_PANEL_IDS.length
      || !WORKSPACE_PANEL_IDS.every(id => data.order.includes(id))) {
      return defaultWorkspaceLayout();
    }
    return {
      version: 1,
      order: data.order,
      columns: validRatio(data.columns, 55),
      rows: validRatio(data.rows, 60),
    };
  } catch {
    return defaultWorkspaceLayout();
  }
}

function validRatio(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.max(25, Math.min(75, value)) : fallback;
}

export function moveWorkspacePanel(layout: WorkspaceLayout, id: WorkspacePanelId, slot: number): WorkspaceLayout {
  const from = layout.order.indexOf(id);
  if (from < 0 || !Number.isInteger(slot) || slot < 0 || slot >= layout.order.length || from === slot) {
    return layout;
  }
  const order = [...layout.order];
  [order[from], order[slot]] = [order[slot], order[from]];
  return { ...layout, order };
}
