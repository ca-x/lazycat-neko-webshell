import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { defineConfig, type Plugin } from "vite";
import { resttyViewportPlugin } from "./scripts/restty-viewport.mjs";

const packageJson = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")) as { version?: string };
const appIconPath = fileURLToPath(new URL("./icon.png", import.meta.url));

function appIconPlugin(): Plugin {
  return {
    name: "neko-app-icon",
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        if (request.url?.split("?")[0] !== "/icon.png") {
          next();
          return;
        }
        response.statusCode = 200;
        response.setHeader("Content-Type", "image/png");
        response.setHeader("Cache-Control", "no-cache");
        response.end(readFileSync(appIconPath));
      });
    },
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "icon.png",
        source: readFileSync(appIconPath),
      });
    },
  };
}

// Restty 0.3.2 exposes decoded Kitty images only inside its renderer. Keep the
// current draw plan on its own canvas, without copying pixels on every frame.
function resttyImagePlacementPlugin(): Plugin {
  const hook = "collectKittyDrawPlan: kittyRenderRuntime.collectKittyDrawPlan,";
  let found = false;
  return {
    name: "neko-restty-image-placements",
    enforce: "pre",
    transform(code, id, options) {
      if (!id.includes("/restty/dist/") || !code.includes(hook)) return;
      found = true;
      const replacement = `collectKittyDrawPlan(...args) {
        const plan = kittyRenderRuntime.collectKittyDrawPlan(...args);
        canvas[Symbol.for("neko.kitty.drawPlan")] = plan;
        return plan;
      },`;
      const source = options?.magicString;
      if (!source) return code.replace(hook, replacement);
      const start = code.indexOf(hook);
      source.overwrite(start, start + hook.length, replacement);
      return { code: source.toString(), map: source.generateMap({ hires: "boundary" }) };
    },
    generateBundle() {
      if (!found) this.error("Restty renderer changed. Check Kitty image preview integration.");
    },
  };
}

export default defineConfig({
  root: "src/frontend",
  base: "./",
  plugins: [appIconPlugin(), resttyImagePlacementPlugin(), resttyViewportPlugin()],
  optimizeDeps: { exclude: ["restty"] },
  define: {
    "import.meta.env.VITE_APP_VERSION": JSON.stringify(packageJson.version ?? ""),
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: true,
  },
  server: {
    host: "127.0.0.1",
    port: 5173,
    proxy: {
      "/api/plugins/tinyasr/model": "http://127.0.0.1:8080",
      "/api/secret-files": "http://127.0.0.1:8080",
      "/lazycat.webshell.v1.CapabilityService": "http://127.0.0.1:8080",
      "/ws": {
        target: "ws://127.0.0.1:8080",
        ws: true,
      },
    },
  },
});
