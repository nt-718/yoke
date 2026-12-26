import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { createReadStream, existsSync } from "node:fs";
import { cp, mkdir, readdir } from "node:fs/promises";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// pdf.js が実行時に読む資料（CJKの文字対応表・標準フォント・wasmを使わない復号）を /pdfjs/ に置く（DEC-20261129-file-viewers）。外部からは取得しない
const PDFJS = join(dirname(fileURLToPath(import.meta.url)), "node_modules/pdfjs-dist");
const PDFJS_FILES: Record<string, RegExp> = { cmaps: /./, standard_fonts: /./, wasm: /^(?:LICENSE_.*|.*_nowasm_fallback\.js)$/ };
const pdfjsAssets = {
  name: "pdfjs-assets",
  configureServer(server: any) {
    server.middlewares.use("/pdfjs", (req: any, res: any, next: () => void) => {
      const [, dir, name] = String(req.url).split("?")[0].split("/");
      const file = join(PDFJS, dir ?? "", basename(name ?? ""));
      if (!PDFJS_FILES[dir]?.test(name ?? "") || !name || !existsSync(file)) return next();
      res.setHeader("content-type", name.endsWith(".js") ? "text/javascript" : "application/octet-stream");
      createReadStream(file).pipe(res);
    });
  },
  async writeBundle(opts: any) {
    for (const [dir, re] of Object.entries(PDFJS_FILES)) {
      const out = join(opts.dir, "pdfjs", dir);
      await mkdir(out, { recursive: true });
      for (const f of await readdir(join(PDFJS, dir))) if (re.test(f)) await cp(join(PDFJS, dir, f), join(out, f));
    }
    await cp(join(PDFJS, "LICENSE"), join(opts.dir, "pdfjs/LICENSE"));
  },
};

// Tauri開発サーバー設定（固定ポート、外部公開しない）
export default defineConfig({
  plugins: [react(), pdfjsAssets],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1", watch: { ignored: ["**/src-tauri/**", "**/target/**", "**/crates/**"] } },
  envPrefix: ["VITE_"],
  // mobile.html はスマホの画面（DEC-20261224-phone-remote）。アプリに同梱し、本体の受信口（crates/yoke-core/src/adapters/remote.rs）が配る
  build: { target: "safari16", outDir: "dist", sourcemap: false, chunkSizeWarningLimit: 2000, rollupOptions: { input: ["index.html", "mobile.html"] } },
  test: { environment: "node", include: ["src/**/*.test.ts"] },
} as any);
