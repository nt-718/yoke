---
status: accepted
date: 2026-12-19
related: [DEC-20261129-single-instance-per-data, DEC-20261130-chat-approvals-questions, DEC-20261212-reuse-build-cache, DEC-20261219-lean-verification]
---

# DEC-20261219-ci-cache-and-faster-tests：CI で Rust の依存のビルドをキャッシュし、テストの実時間の待ちを減らす

## Context and Problem Statement

ユーザーの依頼：「テストコードの実行ってどれぐらいの時間かかるか分析して下さい」→「対応お願いします」。

環境：Apple M3（8コア）、macOS 15、Rust 1.100.0。CI は GitHub Actions の `macos-15`。

**CI**：成功した直近6回の macOS ジョブは約13〜19分。`test:rust` が5分22秒〜8分27秒、`npm run build` が4分53秒〜7分35秒、`lint:rust` が1分47秒〜2分52秒を占める。12/17 の回の `test:rust`（7分31秒）は、コンパイルが約6分30秒、テストの実行が約58秒だった。Rust のキャッシュがなく、毎回すべての依存を作り直していた。

**手元**：ビルド済みなら `test:rust` は約17秒。`yoke-core` のテストでは e2e の85件が時間の合計の約95%を占める。最も長い2件は、承認の期限（4秒）と、前の yoke の終了を待つ時間（2秒×2回）を実時間で待っていた。

## Considered Options

- CI は `Swatinem/rust-cache` で依存をキャッシュし、待ちの長い2件はそのテストの中だけで時間を進める（採用）
- `actions/cache` で `target` を丸ごと保存する
- テストのビルドでは待ち時間の定数をすべて短くする
- テストの並列数を増やす

## Decision Outcome

採用：「CI は `Swatinem/rust-cache` で依存をキャッシュし、待ちの長い2件はそのテストの中だけで時間を進める」。理由：CI の時間の大半は変わらない依存のコンパイルで、待ち時間は本番の値と他のテストに影響させずに縮められるため。

**CI のキャッシュ**：macOS ジョブの `rustup show` の後に `Swatinem/rust-cache` v2.9.3 をコミットで固定して置く。保存は main の実行だけ（`save-if`）とし、PR は main のキャッシュを読むだけにする。PR ごとの保存で容量の上限（10GB）を使い切り、main の分が追い出されるのを防ぐ。workspace のクレートは保存されず、毎回作り直す。

**承認の期限のテスト**：`permission_age_for_test` で最後の問い合わせの時刻を期限の分だけ前にする。期限の値と判定は本番と同じものを通る。「1回目の見回りでは閉じない」ことの確認も足した。

**二重起動のテスト**：`instance::with_wait` で、断られる2回だけ待ち時間を200ミリ秒にする。スレッドごとの値なので、並列に動く他のテストは従来どおり2秒待つ。

どちらも `#[cfg(test)]` で、アプリの動作・画面・IPC・DB スキーマは変えない。

### Consequences

- 良い点：CI で、変わらない依存の再コンパイルを省ける。
- 良い点：2件のテストは約6.2秒→約1.4秒、約4.2秒→約0.6秒になった。
- 悪い点：CI が第三者の action をもう1つ使う。版の更新はコミットの指定を手で変える。
- 悪い点：スイート全体の時間は、手元ではほとんど変わらない（下の確認を参照）。

### Confirmation

- **対象のテスト**：`approval_answered_or_cancelled_in_the_terminal_is_released`・`second_yoke_is_refused_and_leaves_live_runs_alone` と、`instance` の3件が通過。
- **スイート全体**：`yoke-core` の418件は、変更前12.9〜14.3秒、変更後13.1・14.0秒で、差は測定のばらつきの範囲だった。
- **キャッシュの見込み**：依存だけをビルド済みにした複製（`CARGO_INCREMENTAL=0`）で、テストのコンパイルは18.6秒、clippy は24.7秒だった。空の `target` からのテストのコンパイルは105秒。12/17 の CI のログでは、`yoke-core` のコンパイルが始まるまでに、テストで約4分25秒、release ビルドで約3分かかっていた。
- **全体の検査**：`npm run check` の各検査と `npm run lint:rust`。

## Pros and Cons of the Options

### `actions/cache` で `target` を丸ごと保存する

- 悪い点：古い成果物が残って増え続ける。不要な分を除く処理を自分で書くことになる。

### テストのビルドでは待ち時間の定数をすべて短くする

- 悪い点：並列に動くテストの子プロセスが、fork 中にソケットやロックの参照を一時的に残す。待ち時間がその猶予を兼ねているため、無関係のテストが不安定になる。

### テストの並列数を増やす

- 悪い点：24並列でも13.3秒で変わらず、16並列では22.7秒かかって1件が待ち時間切れで落ちた（DEC-20261212-reuse-build-cache の測定と同じ傾向）。

## More Information

### Unverified Points and Constraints

- GitHub 上での実行は未確認。効果が出るのは、main で1回成功してキャッシュが保存された後から。短縮の幅と、キャッシュの保存・復元にかかる時間は、その後の実行で確かめる。
- Cargo.lock・ツールチェーンを変えた回は、変わった依存を作り直す。
