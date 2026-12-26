// 同梱する補助バイナリをビルドし、Tauriのsidecar配置へコピーする。
// yoke-bridge: hooks/status lineから呼ばれる。yoke-cli: スクリプト・AIから起動中のyokeを操作する。
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, chmodSync, existsSync, readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const profile = process.argv[2] === "release" ? "release" : "debug";
const bins = ["yoke-bridge", "yoke-cli"];
const args = ["build", ...bins.flatMap((b) => ["-p", b])];
if (profile === "release") args.push("--release");
execFileSync("cargo", args, { cwd: root, stdio: "inherit" });
const triple = execFileSync("rustc", ["--print", "host-tuple"], { cwd: root }).toString().trim();
for (const bin of bins) {
  const src = join(root, "target", profile, bin);
  const dest = join(root, "src-tauri", "binaries", `${bin}-${triple}`);
  mkdirSync(dirname(dest), { recursive: true });
  // 中身が同じなら写さない。写すと更新時刻が変わり、tauri-build が yoke-app を作り直す（DEC-20261212-reuse-build-cache）
  if (existsSync(dest) && readFileSync(src).equals(readFileSync(dest))) {
    console.log(`${bin} -> ${dest} (unchanged)`);
    continue;
  }
  copyFileSync(src, dest);
  chmodSync(dest, 0o755);
  console.log(`${bin} -> ${dest}`);
}
