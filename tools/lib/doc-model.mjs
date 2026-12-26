import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

export const camelCase = (name) => name.replace(/_([a-z])/g, (_, c) => c.toUpperCase());

export function splitParameters(text) {
  const out = [];
  let depth = 0, start = 0;
  for (let i = 0; i < text.length; i++) {
    if ("<([".includes(text[i])) depth++;
    if (">)]".includes(text[i])) depth--;
    if (text[i] === "," && depth === 0) { out.push(text.slice(start, i)); start = i + 1; }
  }
  out.push(text.slice(start));
  return out.map((part) => part.trim()).filter(Boolean);
}

export function readCommands(root) {
  const src = join(root, "src-tauri/src");
  const modules = {};
  for (const file of readdirSync(join(src, "commands")).filter((name) => name.endsWith(".rs"))) {
    modules["commands/" + file] = readFileSync(join(src, "commands", file), "utf8");
  }
  return extractCommands(readFileSync(join(src, "lib.rs"), "utf8"), modules);
}

export function extractCommands(source, modules = {}) {
  const declared = new Map();
  const patterns = [
    /command!\(\s*([a-z]\w*)\s*\(([^)]*)\)/g,
    /#\[tauri::command(?:\([^\]]*\))?\]\s*(?:pub(?:\(crate\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*\(([^)]*)\)/g,
  ];
  for (const [file, code] of Object.entries({ "lib.rs": source, ...modules })) {
    const prefix = file === "lib.rs" ? "" : file.replace(/(?:\/mod)?\.rs$/, "").replaceAll("/", "::") + "::";
    for (const pattern of patterns) {
      for (const match of code.matchAll(pattern)) {
        const args = splitParameters(match[2]).map((part) => {
          const m = part.match(/^(\w+)\s*:\s*([\s\S]+)$/);
          if (!m) throw new Error(`Unsupported Rust parameter in ${match[1]}: ${part}`);
          return { name: camelCase(m[1]), type: m[2].replace(/\s+/g, " ").trim(), optional: /^Option\s*</.test(m[2]) };
        }).filter(({ type }) => !/^(?:State\s*<|AppHandle\b)/.test(type));
        if (declared.has(match[1])) throw new Error(`Duplicate Tauri command: ${match[1]}`);
        declared.set(match[1], { name: match[1], args, file, path: prefix + match[1], line: code.slice(0, match.index).split("\n").length });
      }
    }
  }
  const registration = source.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
  if (!registration) throw new Error("Tauri generate_handler list not found");
  const paths = registration[1].replace(/\/\/[^\n]*/g, "").split(",").map((s) => s.trim()).filter(Boolean);
  const names = paths.map((path) => path.split("::").at(-1));
  if (new Set(names).size !== names.length) throw new Error("Duplicate registered command");
  const commands = names.map((name, i) => {
    const command = declared.get(name);
    if (command?.path !== paths[i]) throw new Error("Registered command has no parsed signature: " + paths[i]);
    declared.delete(name);
    return command;
  });
  if (declared.size) throw new Error("Unregistered Tauri commands: " + [...declared.keys()].join(", "));
  return commands.sort((a, b) => a.name.localeCompare(b.name));
}

export function commandArguments(command) {
  return command.args.map((arg) => `${arg.name}${arg.optional ? "?" : ""}: ${arg.type}`).join(", ") || "—";
}

export function commandDocument(root) {
  const commands = readCommands(root);
  const lines = ["# Tauri公開コマンドの引数", "", "`npm run docs:generate` で `src-tauri/src/lib.rs` の登録一覧と `src-tauri/src/commands/` の宣言から生成する。直接編集しない。", "", "画面から渡すキーはcamelCase。型はRustの宣言に従い、`?`（Option）は省略可能。AppHandle・Stateはホストが注入するため引数に含めない。Valueの中身・結果・権限は [IPC契約](../14-ipc-contract.md) を参照。", "", `公開コマンド：${commands.length}件。`, "", "| コマンド | JavaScriptから渡す引数（型はRust表記） | 実装 |", "| --- | --- | --- |"];
  lines.splice(6, 0, "## 引数と意味を使い分ける", "", "![画面からコマンドを呼び、結果と変更通知を受け取る](../diagrams/ipc-request.svg)", "", "この一覧は名前・引数・実装位置をコードから照合するための資料です。操作の意味・結果・権限はIPC契約を読み、変更通知の後はsnapshotを再取得します。", "", "## コマンドの一覧", "");
  for (const command of commands) lines.push(`| \`${command.name}\` | \`${commandArguments(command)}\` | [Rust](../../src-tauri/src/${command.file}#L${command.line}) |`);
  return lines.join("\n") + "\n";
}

export function findingsDocument(root) {
  const directory = join(root, "docs/components");
  const lines = ["# 未解決のコンポーネント点検メモ", "", "各設計書の未チェック項目から `npm run docs:generate` で生成する。直接編集しない。修正済みの項目と判断理由は元の設計書・ADRに残る。", "", "| 項目 | 未解決の内容 |", "| --- | --- |"];
  let count = 0;
  for (const file of readdirSync(directory).filter((name) => /^\d\d-.*\.md$/.test(name)).sort()) {
    const text = readFileSync(join(directory, file), "utf8");
    const section = text.split(/^## 点検メモ\s*$/m)[1] ?? "";
    for (const match of section.matchAll(/^- \[ \] \*\*(\d+)\.\s*(.+?)\*\*/gm)) {
      lines.push(`| [${file.slice(0, 2)}-${match[1]}](../components/${file}#点検メモ) | ${match[2].replace(/\|/g, "\\|")} |`);
      count++;
    }
  }
  lines.splice(4, 0, `未解決：${count}件。`, "");
  lines.splice(4, 0, "## 点検メモから修正と検証へ", "", "![領域・要素のID・コード・検証を行き来する](../diagrams/component-reading.svg)", "", "項目のリンクから元の設計書へ進み、操作・状態・実装を確認します。解消したら原稿の点検メモとADRを更新し、この一覧を再生成してください。表示される件数は未チェック項目の数で、深刻度や実機検証の完了を示す数ではありません。", "", "## 未解決の一覧", "");
  return lines.join("\n") + "\n";
}
