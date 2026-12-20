import { createServer } from 'node:http';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, watch } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildDocumentation, validateDocumentation } from './lib/docs-site.mjs';
import { validateScreenshotManifest } from './lib/docs-media.mjs';
import { documentationOutputDifferences, publishDocumentationOutput } from './lib/docs-output.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const output = join(root, 'docs/html');
const args = process.argv.slice(2);
if (args.some((arg) => !['--check', '--serve'].includes(arg)) || args.length > 1) throw new Error('Usage: node tools/build-docs.mjs [--check | --serve]');
const snapshot = mkdtempSync(join(tmpdir(), 'yoke-docs-build-'));
try {
  const result = buildDocumentation(root, snapshot);
  if (args.includes('--check')) {
    const media = validateScreenshotManifest(root);
    const checked = await validateDocumentation(result);
    checked.failures.push(...media.failures);
    const differences = documentationOutputDifferences(snapshot, output);
    if (differences.length) {
      checked.failures.push('docs/html/ is out of date. Run npm run docs:build and commit the HTML output.');
      checked.failures.push(...differences.slice(0, 12));
      if (differences.length > 12) checked.failures.push('... ' + (differences.length - 12) + ' more output differences');
    }
    for (const failure of checked.failures) console.error(failure);
    if (checked.failures.length) process.exitCode = 1;
    else console.log('Saved HTML: ' + result.pages.length + ' pages match their sources; ' + checked.links + ' references passed; ' + media.count + ' screenshot capture records match the images');
  } else {
    publishDocumentationOutput(snapshot, output);
    console.log('Saved ' + result.pages.length + ' documentation pages in docs/html/');
  }
} finally {
  rmSync(snapshot, { recursive: true, force: true });
}
if (args.includes('--serve')) {
  const port = Number(process.env.DOCS_PORT || 4174);
  if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Error('DOCS_PORT must be a valid port');
  const types = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp', '.md': 'text/plain', '.mmd': 'text/plain' };
  const server = createServer((request, response) => {
    if (!['GET', 'HEAD'].includes(request.method)) { response.writeHead(405, { Allow: 'GET, HEAD' }).end(); return; }
    try {
      const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
      const path = resolve(output, '.' + pathname + (pathname.endsWith('/') ? 'index.html' : ''));
      if (!path.startsWith(output + sep) || !existsSync(path) || !statSync(path).isFile()) { response.writeHead(404).end('Not found'); return; }
      response.setHeader('Content-Type', (types[extname(path)] ?? 'application/octet-stream') + (['.html', '.css', '.js', '.json', '.md', '.mmd', '.svg'].includes(extname(path)) ? '; charset=utf-8' : ''));
      response.setHeader('Cache-Control', 'no-store');
      response.writeHead(200).end(request.method === 'HEAD' ? undefined : readFileSync(path));
    } catch { response.writeHead(400).end('Bad request'); }
  });
  const watchers = [];
  let timer;
  const schedule = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      // Reload imported navigation, capture metadata, and rendering code as well as Markdown.
      const rebuilt = spawnSync(process.execPath, [fileURLToPath(import.meta.url)], { cwd: root, encoding: 'utf8' });
      if (rebuilt.status !== 0) console.error(rebuilt.stderr || rebuilt.error?.message || 'Documentation rebuild failed');
      else console.log(rebuilt.stdout.trim() + ' Refresh the browser.');
    }, 150);
  };
  watchers.push(watch(join(root, 'docs'), { recursive: true }, (_, name) => {
    const path = String(name ?? '').replaceAll('\\', '/');
    if (path !== 'html' && !path.startsWith('html/')) schedule();
  }));
  watchers.push(watch(root, (_, name) => { if (String(name ?? '').endsWith('.md')) schedule(); }));
  watchers.push(watch(join(root, 'verification/lean'), (_, name) => { if (name === 'README.md') schedule(); }));
  watchers.push(watch(join(root, 'tools'), { recursive: true }, (_, name) => { if (String(name ?? '').endsWith('.mjs')) schedule(); }));
  server.on('error', (error) => { console.error(error.message); process.exitCode = 1; clearTimeout(timer); watchers.forEach((watcher) => watcher.close()); });
  server.listen(port, '127.0.0.1', () => console.log('Documentation: http://127.0.0.1:' + port + '/ (Ctrl+C to stop)'));
  for (const signal of ['SIGINT', 'SIGTERM']) process.once(signal, () => { clearTimeout(timer); watchers.forEach((watcher) => watcher.close()); server.close(); });
}
