---
status: superseded by DEC-20261130-remove-plugins-and-findings
date: 2026-11-30
amends: [DEC-20261129-safe-html-view]
amended-by: [DEC-20261130-review-findings, DEC-20261130-remove-plugins-and-findings]
---

# DEC-20261130-html-plugins：プラグイン（ユーザーのHTMLを隔離してペインで動かす）

## Context and Problem Statement

ユーザーの依頼：yoke が持たない機能（レビューの閲覧、ガントチャートなど）を、自分で足せるようにしたい。書式は reviewops のYAML、指摘は別ファイル、iframe の影響を説明したうえで iframe を選択（2026-11-30）。計画は `docs/20-plugin-plan.md`。

## Considered Options

- `sandbox="allow-scripts"` の iframe で、専用のスキーム `yoke-plugin://` から配る（採用）
- `srcdoc` の iframe
- 別の WebView
- 承認の記録をDBに置く
- レビューを `reviewops findings` で読む

## Decision Outcome

採用：「`sandbox="allow-scripts"` の iframe で、専用のスキーム `yoke-plugin://` から配る」。理由：iframe の影響を説明したうえで、ユーザーが iframe を選んだため。

**動かし方**：`sandbox="allow-scripts"` の iframe。文書は専用のスキーム `yoke-plugin://<開くたびの識別子>/` から配る。プラグインごとのCSP（`default-src 'none'`、接続・枠・フォーム・直書きスクリプトなし）を応答に付ける。アプリのCSPは `frame-src` だけを `yoke-plugin:` に開く。枠の移動先もこのスキームに限られる。
- `srcdoc` はアプリのCSP（`script-src 'self'`）を引き継いでスクリプトが動かないので使わない。
- 別の WebView は、プロセスを分けられる見込みだが、ダイアログやメニューの上に重なり、Tauri の不安定版APIが要る。やり取りをメッセージだけにしたので、後から移せる。

**守り**
- WebRTC は CSP の `webrtc 'block'` でも止まらず、UDPが外へ出た。全部の枠に注入するスクリプトでAPIを消す（入れ子の枠でも消える）。
- `window.webkit` は枠からも見え、消しても戻る。ネイティブへ送る関数を枠の中で塞ぐ。塞げなくても、Tauri は起動ごとの鍵のない呼び出しを受け付けない（登録したスキームは Tauri では「ローカル」の扱いなので、鍵が最後の守り）。
- メッセージは形・大きさ・同時数を確かめる。キーは、その枠が選ばれているときに、画面の移動・パレットだけを yoke へ渡す。

**承認**：置き場に入れただけでは動かない。画面で権限を見て有効にすると、そのときの中身の hash を記録する。中身が変われば止め、もう一度確認する。開くときに全ファイルをメモリへ読み、hash を確かめたものだけを配る。記録はDBではなく `plugins/.state.json` に置く（バックアップの復元で、古い承認が戻らないように）。DBのスキーマは変えない。有効化・追加・外すは yoke-cli に出さない（AIが書いたプラグインを、AIが有効にできないように）。`plugin list`・`plugin check`・`screen plugin` だけを出す。入れ替え・外すときは `.trash` へ移す。

**読み取り**：manifest の glob に合う、開いた作業フォルダの中の通常のファイルだけ。symlink は途中も含めてたどらない。書式の揺れ（`./`・`//`）は受けない。YAMLはイベントを1つずつ読み、別名と深い入れ子を断る（`YamlLoader` は再帰で、別名を複製する）。

**固まったとき**：iframe は同じプロセスなので、無限ループで yoke の画面全体が固まり、通常の読み直しでは戻らない。メニュー「プラグインを止めて読み直す…」で、確認のあと、プラグインを止めて画面のプロセスを終わらせ、読み直す。終わらせるのは非公開の `_killWebContentProcessAndResetState`（あるかを確かめて呼ぶ。なければ再起動を案内）。画面のプロセスが落ちたとき、応答しないまま終了したときも、次は再開するまで動かさない（`.running` の目印と、2秒ごとの知らせ）。

**同梱のレビュー**：reviewops の `schemaVersion: 2` を読む。reviewops は「`.ai-review` を直接解析せず、`reviewops findings` を使う」としているが、プラグインはコマンドを実行できないので直接読む。fingerprint は計算せず、書かれているときだけ処分と照合する（ないものは「未照合」）。

### Consequences

- 良い点：やり取りをメッセージだけにしたので、後から別の WebView へ移せる。
- 悪い点：iframe は同じプロセスなので、無限ループで yoke の画面全体が固まり、通常の読み直しでは戻らない（メニューから画面のプロセスを終わらせて読み直す）。

### Confirmation

- WKWebView（macOS 15.4）の検証用の小さなプログラム：隔離、WebRTCの漏れと除去、ネイティブへの関数を塞ぐこと、無限ループ中の応答と復帰。
- Rust：glob・manifest・CSP・YAMLの単体テスト、結合テスト（承認した中身だけを配る、読める範囲、異常終了後の停止）。vitest：メッセージ・キー・レイアウトの保存と復元。clippy・fmt・型検査・check:i18n。
- 検証用アプリ（デバッグビルド、AX操作）：
  - 追加・有効化・レビューの表示・ファイルの更新の反映・決着済みの切替・英語・ダーク・表示の状態の引き継ぎ。
  - 攻めるプラグイン：親のDOM・IPC・fetch・別窓・上位と自身の移動・範囲外の読み取りがすべて失敗し、試験サーバへの到達0件。
  - 固まるプラグイン：固まった状態で「キャンセル」は何も起きず、「止めて読み直す」で画面が戻る。fixture CLI のセッションは動き続け、端末の表示も戻る。再開・無効化・正常終了後の自動再開・強制終了後の停止。

## Pros and Cons of the Options

### `srcdoc` の iframe

- 悪い点：アプリのCSP（`script-src 'self'`）を引き継いでスクリプトが動かない。

### 別の WebView

- 良い点：プロセスを分けられる見込み。
- 悪い点：ダイアログやメニューの上に重なり、Tauri の不安定版APIが要る。

### 承認の記録をDBに置く

- 悪い点：バックアップの復元で、古い承認が戻る。

### レビューを `reviewops findings` で読む

- 悪い点：プラグインはコマンドを実行できない。

## More Information

- 変更する判断：docs/18 の「機能の拡張は保留」の例外。CLAUDE.md の「差分・Markdown・端末出力は信頼しない表示データ。HTMLとして実行しない」は変えず、ユーザーが有効にしたプラグインのコードだけを別に扱う。DEC-20261129-safe-html-view の「アプリの CSP の frame-src は開かない」の一部

### Unverified Points and Constraints

- macOS 14、リリースビルド、`tauri dev`（`http://localhost:1420`）での表示。「フォルダから追加…」のダイアログ、キーの転送、枠のクリックでのペインの選択、分割の境界のドラッグ（AXでは操作していない）。画面のプロセスが自然に落ちたとき。非公開のメソッドがないmacOSでの案内。
- IPCが拒否されることは検証用アプリで確かめた。自動テストはCSPの設定まで。
- 検証中、確認を2つ重ねて出した状態で「キャンセル」を押した後に復帰が走ったことが1度あった。原因は特定できていない（その後、1つずつでは再現せず）。確認が重ならないようにした。
- 復帰すると、書きかけの入力（メモリにだけある。DEC-20261126-non-terminal-panes）は失われる。
- 固まっていることの自動検出はしない（隠れたウィンドウではタイマーが止まり、誤検出するため）。
- 大量の描画で yoke の画面がもたつくこと、フォーカスを奪うことは防げない。
- バックアップにプラグインは含まない。
