import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "path";

// Two entry points: the notes UI (index.html) and the popup toolbar (toolbar.html).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1051, strictPort: true },
  build: {
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        toolbar: resolve(__dirname, "toolbar.html"),
      },
    },
  },
});
