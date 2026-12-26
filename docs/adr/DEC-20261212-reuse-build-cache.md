---
status: accepted
date: 2026-12-12
amended-by: [DEC-20261226-worktree-location]
---

# DEC-20261212-reuse-build-cache：ビルドの作り直しをなくし、新しい worktree はビルド済みの target を流用する

## Context and Problem Statement

ユーザーの依頼：「ビルドやテストに毎回どれぐらい時間がかかっているか確認し、高速化できないか検討して下さい」→「解消を行なって下さい」。

環境：Apple M3（8コア）、macOS 15.4、Rust 1.100.0、cargo 1.100.0、@tauri-apps/cli 2.12、TypeScript 7.0.2。

**過去の実行時間**：このリポジトリの Claude Code の記録（49セッション）で、`cargo test` は252回・中央値9秒・上位10%で43秒、clippy は81回・中央値10秒・上位10%で77秒、`tauri build` は93回・中央値26秒・上位10%で69秒。型検査（中央値1秒）・vitest（2秒）・check:i18n／check:components（1秒未満）は軽い。

**今回の実測**：yoke-core を1関数直した後の再ビルドは、テストで約5〜6秒、アプリで約4〜5秒と速い。Rust テストの実行は約14.5秒（402件の合計101秒を8並列。最も長いのは承認の猶予を待つ6.4秒のテスト）。遅いのは次の2つだった。

1. **切り替えのたびの作り直し**：tauri CLI の `tauri build` は `tauri.conf.json` の `bundle.macOS.minimumSystemVersion`（14.0）を `MACOSX_DEPLOYMENT_TARGET` として cargo に渡す。`tauri dev`（`--runner` に記録用のスクリプトを渡して確認）と素の cargo（`cargo test`・clippy・`prepare:bridge`）は渡さない。`objc2`・`objc2-exception-helper`・`libsqlite3-sys`・`mac-notification-sys` のビルドスクリプトはこの変数で作り直すため、そこから tauri・wry・yoke-core まで連鎖して、`cargo test` と `tauri build` を交互にするたびに26〜32秒かかっていた（`cargo build -v` の `Dirty … the env variable MACOSX_DEPLOYMENT_TARGET changed`）。
2. **新しい worktree の初回ビルド**：作業ごとに worktree を作る運用（Rust の編集は main 以外で行う）で、毎回 target が空から始まる。テストのビルド140秒＋アプリ40秒、GUI 確認の `tauri build` まで含めると約6分。worktree の target は合計約270GB あった。

## Considered Options

- ビルドの環境変数をそろえ、sidecar を必要なときだけ写し、新しい worktree には main の target をクローンで写す（採用）
- テストの並列数を増やす
- 依存クレートのデバッグ情報を省く（`debug = false` と `line-tables-only`）
- target を worktree 間で共有する（`CARGO_TARGET_DIR`）
- sccache

## Decision Outcome

採用：「ビルドの環境変数をそろえ、sidecar を必要なときだけ写し、新しい worktree には main の target をクローンで写す」。理由：遅いのは、`MACOSX_DEPLOYMENT_TARGET` の違いで `cargo test` と `tauri build` を交互にするたびに起きる作り直しと、新しい worktree の空の target からの初回ビルドの2つだったため。

**ビルドの環境をそろえる**：`.cargo/config.toml` の `[env]` に `MACOSX_DEPLOYMENT_TARGET = "14.0"` を置く。素の cargo・`tauri dev`・`tauri build` がすべて同じ値でビルドするため、成果物を共有できる。環境変数が既にある場合はそちらを優先する（`force` しない。tauri build は同じ値を渡す）。値の食い違いは `tools/checks/validate_package.py`（`npm run check` の最後）で検出し、`tauri.conf.json` の `minimumSystemVersion` と違えば失敗させる。

**sidecar を必要なときだけ写す**：`scripts/prepare-bridge.mjs` は、`src-tauri/binaries/` の yoke-bridge・yoke-cli が中身まで同じなら写さない。写すと更新時刻が変わり、tauri-build が yoke-app を作り直していた（2〜3秒）。

**worktree を作るスクリプト**：`npm run worktree:new -- <名前>`（`scripts/new-worktree.mjs`）。`../yoke-<名前>` に、main（`--base` で変更可）から同名の枝を作る。node_modules は main へのシンボリックリンクにし、`target/debug` は main（`--from` で変更可）から `cp -c`（APFS の clonefile）で写す。ディスクは書き換えた分しか増えず、依存クレートは作り直さない。workspace のクレートはパスが変わるので作り直す。incremental は場所ごとに分かれるので写さない。写し元がビルド中なら写さない。cargo がビルド中に排他で持つ `.cargo-build-lock` を共有ロックで確かめ、写している間はそのロックを持つ。git は引数の配列で呼び、シェルを通さない。

アプリの動作・画面・IPC・DB スキーマは変えない。

### Consequences

- 良い点：素の cargo・`tauri dev`・`tauri build` が同じ値でビルドするため、成果物を共有できる。
- 良い点：worktree のディスクは書き換えた分しか増えず、依存クレートは作り直さない。
- 悪い点：workspace のクレートはパスが変わるので作り直す。incremental は場所ごとに分かれるので写さない。

### Confirmation

- **作り直しの解消**（yoke-buildspeed worktree）：温めた後に、`prepare:bridge` → `cargo test --workspace --no-run` → clippy（全 workspace／全 targets）→ `tauri build --debug --no-bundle`（別 identifier）→ `cargo build -p yoke-app` を2巡した。`tauri build` 以外は0.2〜0.6秒で、`Dirty` は出なかった。`tauri build` は毎回作り直す `dist/` を埋め込み直すため約5秒で、これは変更前と同じ（変更前は同じ流れで26〜32秒）。
- **tauri dev との共有**：`tauri dev --no-watch --runner <cargo build -v に置き換えるスクリプト>` を `cargo test` と `tauri build` の間に挟み、どの順でも作り直しがないこと（0.2〜0.5秒）を確認した。
- **sidecar**：2回目以降の `prepare:bridge` は `(unchanged)` を出し、yoke-app を作り直さない。
- **worktree スクリプト**：ビルド済みの target（7.3GB）を2.9秒で複製した。続く `prepare:bridge`・テストのビルド・clippy・`tauri build --debug` は合計51秒（新規は約6分）。写し元で `cargo test` のビルド中に実行すると、複製せずに理由を出すことも確認した。試した worktree と枝は削除済み。
- **検査**：`python3 tools/checks/validate_package.py` が `macosDeploymentTarget: "14.0"` を出して成功。値を変えると失敗することも確認した。

## Pros and Cons of the Options

### テストの並列数を増やす

- 悪い点：16・32並列は8並列より遅くなり、時間に依存するテストが1〜2件落ちた。

### 依存クレートのデバッグ情報を省く（`debug = false` と `line-tables-only`）

- 良い点：ディスクは約半分（5.0→2.6GB）になる。
- 悪い点：新規ビルドの時間は誤差の範囲だった。

### target を worktree 間で共有する（`CARGO_TARGET_DIR`）

- 悪い点：ビルドのロックで並行する作業が待ち合わせになる。`target/debug/yoke-cli` などの最終成果物も取り合いになる（tauri dev が sidecar で上書きする既知の問題）。

### sccache

- 悪い点：別途の導入が要り、クローンで足りた。

## More Information

### Unverified Points and Constraints

- main の `target/debug/build` には古い成果物がたまっていて（24GB・約12.7万ファイル）、そこから写すと複製に約34秒かかる（掃除した target なら2〜3秒）。`cargo clean` は main の利用者と並行するセッションのビルドに響くため、この変更では行っていない。既存の worktree の target（合計約270GB）も消していない。
- `cp -c` は APFS 上でだけ容量を共有する。別のボリュームに worktree を作ると、通常のコピーになるか失敗する（失敗しても worktree は作られ、初回ビルドが長いだけ）。
- 写し元に Cargo.lock や機能の違いがあると、その分は作り直す。
- release プロファイル（`npm run build`）は複製しない。`tauri build`（release）と `prepare:bridge:release` は従来どおり同じ値でビルドする。
