import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath, URL } from "node:url";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;
const resolvedHost = host || "127.0.0.1";

export default defineConfig(async () => ({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  clearScreen: false,
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes("node_modules")) return undefined;
          if (
            id.includes("node_modules/react/")
            || id.includes("node_modules/react-dom/")
            || id.includes("node_modules/scheduler/")
          ) {
            return "vendor-react";
          }
          if (id.includes("node_modules/lucide-react/")) return "vendor-icons";
          if (id.includes("node_modules/@xterm/")) return "vendor-xterm";
          if (id.includes("node_modules/react-virtuoso/")) return "vendor-virtuoso";
          if (
            id.includes("node_modules/framer-motion/")
            || id.includes("node_modules/motion-dom/")
            || id.includes("node_modules/motion-utils/")
          ) {
            return "vendor-framer";
          }
          if (
            id.includes("node_modules/@xyflow/")
            || id.includes("node_modules/zustand/")
          ) {
            return "vendor-flow";
          }
          if (id.includes("node_modules/@radix-ui/")) return "vendor-radix";
          if (
            id.includes("node_modules/react-markdown/")
            || id.includes("node_modules/remark-")
            || id.includes("node_modules/rehype-")
            || id.includes("node_modules/unified/")
            || id.includes("node_modules/mdast-")
            || id.includes("node_modules/micromark")
            || id.includes("node_modules/hast-")
            || id.includes("node_modules/unist-")
          ) {
            return "vendor-markdown";
          }
          if (
            id.includes("node_modules/prismjs/")
            || id.includes("node_modules/react-simple-code-editor/")
          ) {
            return "vendor-editor";
          }
          return undefined;
        },
      },
    },
  },
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: "./src/test/setup.tsx",
    exclude: ["**/node_modules/**", "**/e2e/**", "scripts/gpui-workspace.test.mjs"],
  },
  server: {
    port: 1420,
    strictPort: true,
    host: resolvedHost,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
}));
