# 公開用ソースとリリース

公開用のソースを作り、内容を点検してから公開する手順です。履歴を持つ開発チェックアウトと、履歴を含まない公開用の書き出しを分けて扱います。

## 先に押さえること

- check:publicは公開候補の内容を検査します。実会話・認証値・他プロジェクトの原文を含めません。
- export:publicは新しい出力先へソース・一覧・アーカイブを作り、元の履歴を持ち込みません。
- 生成・検査と、GitHubへの公開・リリースは別の操作です。

## 公開前に確かめる順番

![公開前に確かめる順番](diagrams/release-flow.svg)

例：既にある出力先へ重ねて書き出さず、新しい出力先を選びます。書き出しの成功は、外部公開の完了を意味しません。

ソースは [MIT License](../LICENSE)。現在のチェックアウトの検査と、過去の開発履歴を公開しないための書き出しを分けて行う。

## 検査

```bash
npm ci
python3 -m venv .venv
.venv/bin/python3 -m pip install -r requirements-dev.txt
npm run check
npm run lint:rust
npm run build
```

`npm run build` は署名・公証なしのローカル用 `.app` を作る。配布するバイナリの署名・公証、認証済みCLIでの実通信、macOSの通知・IME等の実機確認は、実施したものだけリリースノートに記録する。開発データは [CONTRIBUTING.md](../CONTRIBUTING.md) の手順で分ける。

## 過去ログを含まないソースを作る

公開前の開発リポジトリ（今の `nt-718/yoke-private`）の履歴には、公開対象外の実会話・他プロジェクトの記録が含まれていた。現在のファイルを削除しても過去コミットには残るため、その開発リポジトリをそのまま公開へ切り替えず、書き出したソースから今のリポジトリを作った（DEC-20261213-public-repo-as-source）。この節の手順は、同じ種類の書き出しを作り直すときに使う。

```bash
npm run check:public
npm run export:public
```

`.public/yoke/` に現在のソース・文書・LICENSEを作り、隣の `.public/yoke.source-manifest.json` にファイルのhashと実行権限を記録する。同じファイルだけを含む `.public/yoke.tar.gz` も作る。マニフェストはこの書き出しの検証記録で、開発を続けるソースの中には含めない。`.git`、過去コミット、remote、非公開の退避物、依存・ビルド結果は含めない。既存の出力先は上書きしない。別の出力先は `npm run export:public -- /absolute/new-directory` で指定する。

元リポジトリの追跡ファイルと未追跡の公開候補を列挙し、削除済みファイルを除く。禁止パス、認証値の典型パターン、個人の絶対パス、symlink、5 MiBを超えるファイルがあると失敗する。書き出し後も同じ検査を行い、各ファイルのSHA-256を記録する。この検査は、あらゆる秘密情報や画像内の内容を自動判定するものではない。公開する変更の差分と画像は人も確認する。

出力先でも `npm ci`・Python依存の導入・`npm run check` を実行できる。公開に使うのはこの新しいソースで、元の `.git` をコピーしたり、過去ログを含むbundleを持ち込んだりしない。

## GitHubへ載せるとき

出力先から新しい履歴を作り、公開先へ送る。元の非公開リポジトリの履歴・PR・タグ・他の作業ツリーは書き換えない。公開先の可視性は、公開直前に確認する。

新しい公開履歴を使った後は、`npm run check:public -- --history` で全参照の禁止パスも検査する。既存の開発履歴に対しては、この検査が失敗することを想定している。

公開時にGitHubのPrivate vulnerability reportingを有効にし、公開先の名前が変わる場合はREADME・package.json・SECURITY.md等のリポジトリURLも揃える。

## 公開後の開発（DEC-20261213-public-repo-as-source）

| 対象 | 扱い |
| --- | --- |
| 正本 | `nt-718/yoke`。履歴は書き出したソースから始まる。開発・PR・Issue・CIはここで行う |
| 公開前の開発リポジトリ | `nt-718/yoke-private` に改名し、非公開の記録として残す。新しいコミットを足さない。そこからマージ・cherry-pick・bundleで履歴を持ち込まない |
| Issueの番号 | ADR・状態ファイルの「公開前の Issue #N」は `yoke-private` の番号で、今のリポジトリの番号とは別。開いていたIssueは今のリポジトリへ作り直し、元は移した先を書いて閉じた |
| 手元の置き場所 | 今のリポジトリを元と同じパスに置いた。公開前のチェックアウトと作業ツリーは手元から消した（GitHub の `yoke-private` には残る。DEC-20261213-public-repo-as-source の追記）。作業ツリーは今のリポジトリから `npm run worktree:new` で作る |
| 退避物と開発データ | `.private/`・`.dev-data/` は無視対象で、リポジトリと一緒には移らない。必要なものだけ手で持ってくる |

変更ごとに `npm run check:public` を通す。公開後のCIは `--history` で全履歴も検査する。

GitHubの `Checks` workflowは文書・コード・公開候補ファイルを検査する。脆弱性報告の窓口は [SECURITY.md](../SECURITY.md)。配色などの同梱物は [第三者の表記](../THIRD_PARTY_NOTICES.md) を参照する。
