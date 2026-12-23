// Builds the page that `lattice explore` embeds. The result is committed, because installing the
// CLI from Git has no Node build step, so the file names are fixed and CI checks that it is current.
import react from "@vitejs/plugin-react";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

// The licences of the code that ends up in the built script, which require them to travel with it.
const notices = ["react", "react-dom", "scheduler", "d3-force", "d3-quadtree", "d3-dispatch", "d3-timer"]
  .concat("marked", "@fontsource-variable/manrope")
  .map((name) => `${name}\n\n${readFileSync(path(`node_modules/${name}/LICENSE`), "utf8").trim()}`)
  .concat(`Lobe Icons provider marks\n\n${readFileSync(path("src/explorer/provider-icons/LICENSE"), "utf8").trim()}`)
  .concat(`Phosphor Icons\n\n${readFileSync(path("src/explorer/icons-LICENSE"), "utf8").trim()}`)
  .join("\n\n")
  .replaceAll("\r\n", "\n");

export default defineConfig({
  root: path("src/explorer"),
  base: "./",
  publicDir: false,
  plugins: [react()],
  build: {
    outDir: path("../crates/lattice-ontology/explorer"),
    emptyOutDir: true,
    // The mark is inlined, so that the page is exactly three files.
    assetsInlineLimit: 100_000,
    modulePreload: false,
    rollupOptions: {
      output: {
        banner: `/*!\n${notices.replaceAll("*/", "* /")}\n*/`,
        entryFileNames: "app.js",
        assetFileNames: "app[extname]",
      },
    },
  },
});
