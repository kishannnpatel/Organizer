import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

// Port fixe : tauri.conf.json (build.devUrl) pointe dessus.
// En mode test (Vitest), Svelte doit être résolu dans sa version navigateur.
export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  resolve: mode === "test" ? { conditions: ["browser"] } : undefined,
  test: {
    environment: "jsdom",
    include: ["ui/src/**/*.spec.ts"],
  },
}));
