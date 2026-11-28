import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Tauri expects a fixed port for the dev server.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // Cargo writes build artifacts into src-tauri/target — watching those
    // files on Windows crashes Vite with EBUSY.
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
