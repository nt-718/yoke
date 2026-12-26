import { createServer } from "node:http";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, extname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";
import { diagramConfig, diagramHash, diagramSources } from "../lib/diagrams.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const moduleRoot = join(root, "node_modules/mermaid/dist");
const executablePath = process.env.CHROME_BIN || [
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser",
].find(existsSync);
if (!executablePath) throw new Error("Set CHROME_BIN to Chrome or Chromium");
const version = JSON.parse(readFileSync(join(root, "node_modules/mermaid/package.json"), "utf8")).version;
const server = createServer((req, res) => {
  if (req.url === "/") {
    res.setHeader("Content-Type", "text/html; charset=utf-8");
    res.end('<!doctype html><meta charset="utf-8"><body><script type="module">import mermaid from "/mermaid.esm.min.mjs"; window.mermaid = mermaid;</script>');
    return;
  }
  const file = resolve(moduleRoot, `.${decodeURIComponent(req.url.split("?")[0])}`);
  if (!file.startsWith(moduleRoot + sep) || !existsSync(file)) { res.writeHead(404).end(); return; }
  res.setHeader("Content-Type", extname(file) === ".mjs" || extname(file) === ".js" ? "text/javascript" : "application/octet-stream");
  res.end(readFileSync(file));
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
let browser;
try {
  browser = await puppeteer.launch({ executablePath, headless: true, args: ["--disable-background-networking"] });
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitForFunction(() => !!window.mermaid);
  const selected = new Set(process.argv.slice(2));
  for (const { name, source } of diagramSources(root)) {
    if (selected.size && !selected.has(name)) continue;
    let svg = await page.evaluate(async ({ name, source, config }) => {
      window.mermaid.initialize({ ...config, deterministicIDSeed: name });
      const result = await window.mermaid.render(name, source);
      // Mermaid can serialize HTML <br> tags inside SVG foreignObject. Re-serialize
      // the browser's DOM so the committed image is valid standalone XML too.
      const container = document.createElement("div");
      container.innerHTML = result.svg;
      const image = container.querySelector("svg");
      const [, , width, height] = image.getAttribute("viewBox").split(/\s+/).map(Number);
      image.setAttribute("width", String(Math.ceil(width)));
      image.setAttribute("height", String(Math.ceil(height)));
      image.style.maxWidth = "none";
      return new XMLSerializer().serializeToString(image);
    }, { name, source, config: diagramConfig });
    svg = svg.replace("<svg ", `<svg data-source-sha256="${diagramHash(source, version)}" `);
    writeFileSync(join(root, "docs/diagrams", `${name}.svg`), svg + "\n");
    console.log(`Rendered ${name}.svg`);
  }
} finally {
  if (browser) await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
