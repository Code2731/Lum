import React from "react";
import ReactDOM from "react-dom/client";
import "./index.css";
import App from "./App";

const WorkspaceLab = React.lazy(() => import("./components/layout/WorkspaceLab"));
const workspaceLab = import.meta.env.VITE_WORKSPACE_LAB === "1"
  || new URLSearchParams(window.location.search).get("workspace-lab") === "1";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  workspaceLab
    ? <React.Suspense fallback={<p>작업 공간 불러오는 중...</p>}><WorkspaceLab /></React.Suspense>
    : <React.StrictMode><App /></React.StrictMode>,
);
