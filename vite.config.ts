import { fileURLToPath } from "node:url";

import { defineConfig } from "vite";

// Set by `tauri ios dev` / `tauri android dev` so devices can reach the dev server.
const host = process.env.TAURI_DEV_HOST;

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  root: "ui",
  // Keep Rust errors visible in the terminal.
  clearScreen: false,
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "safari16",
    // The main window, and the quick entry panel's window (ADR-0064 rule 6).
    rolldownOptions: {
      input: {
        main: fileURLToPath(new URL("ui/index.html", import.meta.url)),
        quickEntry: fileURLToPath(new URL("ui/quick-entry.html", import.meta.url)),
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    // The WebSocket for hot reload; `server.ws` replaces the deprecated `server.hmr` keys.
    ...(host ? { ws: { protocol: "ws", host, port: 1421 } } : {}),
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
});
