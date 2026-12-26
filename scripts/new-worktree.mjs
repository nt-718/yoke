// 作業用の git worktree を作り、ビルド済みの target を APFS のクローンで流用する（DEC-20261212-reuse-build-cache）。
//   node scripts/new-worktree.mjs <名前> [--base <ref>] [--from <フォルダ>] [--no-target]
// 例：node scripts/new-worktree.mjs termside → ../yoke-termside に、main から枝 termside を作る。
// - node_modules は main のものへのシンボリックリンクにする（npm install を省く）。
// - target/debug は --from（既定は main の作業ツリー）から `cp -c`（clonefile）で写す。ディスクは書き換えた分しか増えず、
//   依存クレートを作り直さずに済む（新規なら約3分 → 自前のクレートだけで約45秒）。incremental は場所ごとなので写さない。
// - 写し元がビルド中なら写さない（cargo の .cargo-build-lock を共有ロックで確かめ、写す間も持つ）。
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, symlinkSync } from "node:fs";
import { basename, dirname, isAbsolute, join, resolve } from "node:path";

const argv = process.argv.slice(2);
const opt = (name) => {
  const i = argv.indexOf(name);
  if (i < 0) return undefined;
  const v = argv[i + 1];
  argv.splice(i, 2);
  return v;
};
const flag = (name) => {
  const i = argv.indexOf(name);
  if (i >= 0) argv.splice(i, 1);
  return i >= 0;
};
const noTarget = flag("--no-target");
const base = opt("--base") ?? "main";
const fromOpt = opt("--from");
const name = argv[0];
if (!name || argv.length > 1 || name.startsWith("-")) {
  console.error("使い方: node scripts/new-worktree.mjs <名前> [--base <ref>] [--from <フォルダ>] [--no-target]");
  process.exit(2);
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
// 一番目の worktree が main の作業ツリー（このスクリプトをどの worktree から呼んでも同じ）
const main = git("worktree", "list", "--porcelain").split("\n")[0].replace(/^worktree /, "");
const dest = isAbsolute(name) ? name : join(dirname(main), `${basename(main)}-${name}`);
const branch = basename(name);
if (existsSync(dest)) {
  console.error(`既にあります: ${dest}`);
  process.exit(1);
}

execFileSync("git", ["-C", main, "worktree", "add", "-b", branch, dest, base], { stdio: "inherit" });

const modules = join(main, "node_modules");
if (existsSync(modules)) {
  symlinkSync(modules, join(dest, "node_modules"));
  console.log(`node_modules -> ${modules}`);
}

if (!noTarget) {
  const from = resolve(fromOpt ?? main, "target", "debug");
  const lock = join(from, ".cargo-build-lock");
  const entries = existsSync(from)
    ? readdirSync(from).filter((e) => e !== "incremental" && !/^\.cargo-.*lock$/.test(e)).map((e) => join(from, e))
    : [];
  if (entries.length === 0) {
    console.log(`写せる target がありません（${from}）。初回のビルドは時間がかかります。`);
  } else {
    const out = join(dest, "target", "debug");
    mkdirSync(out, { recursive: true });
    const started = Date.now();
    // 共有ロックを取れないのは、写し元で cargo がビルド中のとき。持っている間は写し元のビルドが待つ
    const holdLockAndCopy = [
      "import fcntl, os, subprocess, sys",
      "lock = sys.argv[1]",
      "if os.path.exists(lock):",
      "    fd = os.open(lock, os.O_RDONLY)",
      "    try: fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)",
      "    except OSError: sys.exit(75)",
      "sys.exit(subprocess.call(sys.argv[2:]))",
    ].join("\n");
    const r = spawnSync("python3", ["-I", "-c", holdLockAndCopy, lock, "cp", "-c", "-R", ...entries, out], { stdio: "inherit" });
    if (r.status === 75) {
      console.error(`写し元がビルド中のため target を写しませんでした（${from}）。終わってから写すか、--from で別の作業ツリーを指定してください。`);
    } else if (r.status !== 0) {
      console.error(`target の複製に失敗しました（終了コード ${r.status}）。初回のビルドは時間がかかります。`);
    } else {
      console.log(`target/debug を ${from} から複製しました（${((Date.now() - started) / 1000).toFixed(1)}秒）`);
    }
  }
}
console.log(`\n作成しました: ${dest}（枝 ${branch}、元 ${base}）`);
