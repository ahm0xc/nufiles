import { resolve } from "node:path";
import { defineConfig } from "electron-vite";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  main: {},
  preload: {},
  renderer: {
    resolve: {
      alias: {
        "@renderer": resolve("src/renderer/src"),
      },
    },
    plugins: [react(), tailwindcss()],
    build: {
      assetsInlineLimit: 0,
      rollupOptions: {
        input: {
          index: resolve("src/renderer/index.html"),
          preview: resolve("src/renderer/preview.html"),
        },
      },
    },
  },
});
