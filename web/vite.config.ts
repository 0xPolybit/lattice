import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const repositoryRoot = fileURLToPath(new URL("..", import.meta.url));
const brandAssets = fileURLToPath(new URL("../assets", import.meta.url));

export default defineConfig({
  plugins: [react(), tailwindcss()],
  publicDir: brandAssets,
  server: {
    fs: {
      allow: [repositoryRoot],
    },
  },
});
