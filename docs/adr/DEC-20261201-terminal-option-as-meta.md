---
status: accepted
date: 2026-12-01
---

# DEC-20261201-terminal-option-as-meta：端末の ⌥ をメタキーにする設定

## Context and Problem Statement

memo の E。nvim などの `<M-…>` を使うには、⌥ をメタキー（Esc＋キー）として送る必要がある。今は `macOptionIsMeta: false` 固定で、⌥F は「ƒ」などの記号になる。

## Considered Options

- 設定「⌥ をメタキーにする」を足す（既定はオフ）（採用）
- 左右の ⌥ を使い分ける

## Decision Outcome

採用：「設定「⌥ をメタキーにする」を足す（既定はオフ）」。理由：nvim などの `<M-…>` を使うには ⌥ をメタキーとして送る必要があるが、`macOptionIsMeta: false` 固定で ⌥F が記号になっていたため。既定をオフにするのは、日本語・記号の入力を変えないため。

**設定**：設定 → 一般 → 端末の「⌥ をメタキーにする」（`terminalOptionAsMeta`）。既定はオフ（日本語・記号の入力を変えない）。変えると、開いている端末・シェル・エディタのペインにすぐ効く。

**⌥¥ は除く**：JISキーボードでは ⌥¥ が「\」を打つ手段なので、オンのときも配列の文字のまま送る（`KeyboardEvent.code` が `IntlYen` のとき。USキーボードにはこのキーがない）。

**アプリのショートカット**：⌥ だけの組み合わせは使っていない（⌥⌘T・⌥⌘E・⌥⌘矢印は ⌘ を含むので、今までどおりアプリが受ける）。「yoke を呼ぶキー」（DEC-20261201-global-hotkey）に登録した ⌥ の組み合わせは、端末には届かない。

**しないこと**：左右の ⌥ の使い分け（xterm.js の設定は左右を区別しない）。チャットの入力欄の ⌥。

**yoke-cli**：口は作らない。設定の取得・更新は yoke-cli にまだない（DEC-20261128-cli-skill-management の未対応）。

### Consequences

- 悪い点：「yoke を呼ぶキー」（DEC-20261201-global-hotkey）に登録した ⌥ の組み合わせは、端末には届かない。

### Confirmation

- Rust：`terminal_option_as_meta_is_off_by_default`。vitest：`src/features/terminal/optionKey.test.ts`。型検査、check:i18n、clippy、fmt。
- WKWebView（macOS 15.4.1）の小さな検証プログラムに、プロセス内でキーイベントを渡して、xterm.js 6.0.0 の動きを見た：オンで ⌥F・⌥B・⌥.・⌥1・⌥Space が Esc＋キー、⌥⇧F が Esc＋F、⌃⌥B が Esc＋^B、⌥¥ が Esc＋\（除く前）。オフで今までどおり記号。⌥Enter は、どちらでも Esc＋CR。

## Pros and Cons of the Options

### 左右の ⌥ を使い分ける

- 悪い点：xterm.js の設定は左右を区別しない。

## More Information

### Unverified Points and Constraints

- アプリ本体での操作（設定の切替、開いている端末への反映、⌥¥）。
- 実際のキーボードでの ⌥E・⌥I・⌥N・⌥U・⌥`（アクセントの組み立てに使うキー）。検証プログラムは実際の入力とは別の経路で、組み立ての途中の状態を再現できていない。オンのときに、次の文字にアクセントが付いて届く可能性がある。
- 日本語入力がオン（ひらがな）のときの ⌥＋キー。
