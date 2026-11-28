import { defineConfig } from "@playwright/test";

// Screens run in a browser with fake data (`--mode mock`); the real window is checked
// separately in a nested X display.
// Agents working side by side each set their own E2E_PORT.
const port = Number(process.env.E2E_PORT ?? 5174);

export default defineConfig({
  testDir: "e2e",
  outputDir: "test-results",
  use: { baseURL: `http://localhost:${port}`, viewport: { width: 1440, height: 900 }, colorScheme: "dark" },
  webServer: { command: `npx vite --mode mock --port ${port} --strictPort`, port, reuseExistingServer: false },
});
