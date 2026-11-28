import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

// `npm run dev:mock` serves the screens with fake data instead of the Rust side, for
// Playwright and for designing in a browser.
export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  resolve: { conditions: ["browser"], alias: { $lib: "/src/lib" } },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.ts"],
  },
});
