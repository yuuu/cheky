import { defineConfig } from "vitest/config";

// Unit tests for the framework-free modules in src/lib (no Svelte / Tauri runtime needed).
export default defineConfig({
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
