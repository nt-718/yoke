# 保存・権限・障害対応

保存・操作・終了の境界を、利用者のデータを失わない観点から確認する資料です。通常の保存、外部ファイルへの反映、停止、障害時の復旧を順に読みます。

## 先に押さえること

- SQLiteと管理本文はローカルの平文ファイルです。認証は導入済みCLIに任せます。
- WebViewは限定したコマンドを呼びます。原本の更新では範囲・版・差分を検証します。
- ペインを閉じる、runを止める、アプリを終了する、worktreeを削除する操作は別です。

## 表示・実行・原本の境界

![表示・実行・原本の境界](diagrams/operation-boundaries.svg)

例：未追跡ファイルがあるworktreeは、その状態を解消するまで削除を止めます。画面を閉じるだけの操作へ削除を結びつけません。

## ローカル保存

macOS app data配下にDB、管理するknowledge/skills、revisions、backups、runtimeを分ける。workspaceや外部nativeファイルは登録した場所を原本とする。

SQLiteとMarkdown本文は既定でローカルの平文ファイル。暗号化を実装していない段階で暗号化済みと説明しない。認証は既存CLIに任せる。Keychainへの任意登録・起動時の秘密値の注入は未実装で、`secretReferences` は参照名のメタデータのみ。

runtime tokenとsocket/設定ファイルはユーザー専用権限にする。アプリが追加した一時ファイルだけを終了時に削除する。実行ファイル、native設定、リポジトリ全体を掃除しない。

## プロセスと終了

停止ボタンは対象runへのinterrupt→grace period→必要ならterminate。force killは別の明示操作。ProcessGroup/sessionのAPIを使い、同名CLIをまとめてkillしない。

macOSのウィンドウ閉じる操作とアプリ終了を区別。V1のsupervisorはホストと同じ寿命。Cmd+Q時は稼働runを列挙し、終了による停止を説明する。プロセスの孤児化を避け、次回起動で前回runをlost/exited等へ復旧する。

既存PIDへのsignalは所有権/起動情報を検証できる場合のみ。PID再利用で別アプリを停止しない。スリープ中もローカル計算が続くと案内しない。

## ファイル操作

登録時と書込時にcanonical pathと対象範囲を検証。symlink、パストラバーサル、ディレクトリ置換を検査。OSファイル選択で許可された範囲をdomain IDへ対応させ、rendererから任意パスを書かせない。

書込はexpectedHashを要求し、同一ディレクトリのtemp→flush/fsync→renameを基本とする。権限と必要な改行を維持する。rollback用旧版を確保する。managed block外を変更しない。

worktree削除前にGit状態と稼働参照を調べる。dirty/未追跡ファイルがあれば既定で停止。Git metadataの破壊的変更やforce removeをバックグラウンドで行わない。

## WebView境界

Tauri capabilityは必要コマンドだけ。汎用shell.execや任意file.writeを公開しない。リモートページをアプリ権限のあるWebViewへ読み込まない。CSPを設定する。

Markdownはサニタイズし、端末/差分内容をHTMLとして実行しない。外部リンクはスキームallowlistとnative openerを使う。terminal由来のクリップボード操作やファイル転送等の拡張は既定で無効または明示操作とする。

## ローカル受信口

hook/statusline/OTLPはloopbackへ限定。run tokenの検証、payload上限（初期1MiB、OTLP batchは別設定）、timeout、rate limit、schema検証、source-run対応を実装。CORSで外部Webページを許可しない。CORSだけを認証の代わりにしない。

ネイティブプロセスがeventを送るのは同一ユーザーの信頼範囲という前提。これを別ユーザーやマルウェアからの完全隔離と説明しない。

## ログと保持

既定で生の端末ログ、全プロンプト、API応答本文をディスクへ保存しない。PTYの画面表示は必要。診断はID、時刻、adapter、event種別、error分類等の最小限。

OTelのprompt/content記録を追加で有効化しない（起動元の環境にあってもCLIへ渡さない）。OTelのイベント（logs）は権限モードの変化を知るためだけに受け、ほかのイベントは保存せずに捨てる（DEC-122）。秘密値、Authorization、env全量、Keychain値をログに書かない。手動エクスポートは対象と含まれる内容を表示する。

## DBとバックアップ

単一writerを基本とし、WAL、foreign_keys、busy timeoutを設定。migration前はSQLite online backup API等で整合したbackupを取る。WAL稼働中のdb本体だけのコピーをbackupと呼ばない。

backupはDBと管理本文/manifestを同じ世代へ揃える。既定は手動＋migration前、世代数5。復元時は稼働runを止め、既存保存先を退避する。参照している外部原本を復元で上書きしない。

## 性能の初期目標

Apple Silicon実機で5セッションを想定。タイピングと画面切替が固まらず、起動/終了を取りこぼさないことを優先する。端末スクロールバック既定10000行。大量出力はbounded queueとbatchingで処理し、黙って出力を捨てない。

知識索引は1万項目でもUIをブロックせず検索できる構成。巨大ファイルの読込上限、差分サイズ上限、進捗/キャンセルを用意する。数値SLAは実機測定後に記録する。

## 脆弱性の報告と公開用ソース

非公開の報告先は [SECURITY.md](../SECURITY.md)。実会話・元ログ・他プロジェクトの指示原文を公開用fixtureに含めない。公開対象と履歴の分離は [公開手順](21-open-source-release.md) に従う。
