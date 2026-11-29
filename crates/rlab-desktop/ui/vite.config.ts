import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

// `npm run dev:mock` serves the screens with fake data instead of the Rust side, for
// Playwright and for designing in a browser.
export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  clearScreen: false,
  build: {
    rollupOptions: {
      output: {
        // Libraries in their own chunk, the app's code in another. Tabs other than the
        // playbook, Settings and the plan overlay load on first use (see Lazy.svelte);
        // the chart library stays with the Runs tab, its only user.
        manualChunks: (id: string) =>
          id.includes("/node_modules/") && !id.includes("/node_modules/uplot/") ? "vendor" : undefined,
      },
    },
  },
  server: { port: 5173, strictPort: true },
  resolve: { conditions: ["browser"], alias: { $lib: "/src/lib" } },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.ts"],
  },
});
