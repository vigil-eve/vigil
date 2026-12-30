import { defineConfig } from "vite";
import { resolve } from "node:path";

// The front end lives in src/; Tauri loads it from the dev server (1420) or from dist/.
export default defineConfig({
  root: "src",
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2022",
    rollupOptions: {
      input: {
        startup: resolve(import.meta.dirname, "src/startup.html"),
        overlay: resolve(import.meta.dirname, "src/overlay.html"),
        travel: resolve(import.meta.dirname, "src/travel.html"),
        context: resolve(import.meta.dirname, "src/context.html"),
        trips: resolve(import.meta.dirname, "src/trips.html"),
        settings: resolve(import.meta.dirname, "src/settings.html"),
        mapper: resolve(import.meta.dirname, "src/mapper.html"),
        zkill: resolve(import.meta.dirname, "src/zkill.html"),
        website: resolve(import.meta.dirname, "src/website.html"),
        zoom: resolve(import.meta.dirname, "src/zoom.html"),
      },
    },
  },
});
