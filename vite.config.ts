import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// O Tauri define TAURI_DEV_HOST quando o dev server precisa ser acessível por outro host.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [svelte()],
  // O Tauri mostra os próprios logs; limpar a tela esconde o primeiro erro do Rust.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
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
});
