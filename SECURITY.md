# Security policy / 脆弱性の報告

Use the private reporting channel described below. The diagram is a navigation aid; the reporting policy and information to include remain in the sections that follow. 下記の非公開の窓口を使います。図は報告先と必要な情報へ進むための案内です。

## Reporting flow / 報告の流れ

![Reporting flow / 報告の流れ](docs/diagrams/reporting-flow.svg)

- Establish a private channel before sharing details. 詳細を送る前に非公開の窓口を確認します。
- Use fictional minimal examples and remove credentials or unrelated code. 架空の最小例を使い、認証値や無関係のコードを除きます。

## Private reports / 非公開の報告

Use GitHub's [private vulnerability report form](https://github.com/nt-718/yoke/security/advisories/new) when it is available. Do not post vulnerability details, exploit code, credentials, real conversations, or unrelated project data in a public issue.

GitHubの [非公開の報告フォーム](https://github.com/nt-718/yoke/security/advisories/new) を利用してください。脆弱性の詳細・攻撃コード・認証値・実会話・他プロジェクトのデータを公開Issueに書かないでください。

If the form is unavailable, open a [private-contact request](https://github.com/nt-718/yoke/issues/new?template=security_contact.yml&title=Private+security+contact+request) containing **only a request for a private reporting channel**. Wait for the maintainer to provide that channel before sharing details. A contact request must not include the finding, affected private paths, logs, or attachments.

フォームが表示されない場合は、[非公開窓口への連絡依頼](https://github.com/nt-718/yoke/issues/new?template=security_contact.yml&title=Private+security+contact+request) に **窓口を知りたい旨だけ** を記載してください。メンテナーから非公開の送付先を案内するまで、内容を送らないでください。連絡依頼には指摘の内容・個人のパス・ログ・添付を含めないでください。

When publishing a new repository from the source export, enable **Settings → Security → Private vulnerability reporting** and update repository links if its owner or name changes. The private development repository is not the public reporting destination; the [release procedure](docs/21-open-source-release.md) keeps its history private.

ソースを書き出して新しいリポジトリを公開する際は、**Settings → Security → Private vulnerability reporting** を有効にし、所有者や名前が変わる場合は報告先のリンクも変更してください。元の非公開開発リポジトリの履歴は [公開手順](docs/21-open-source-release.md) に従って公開対象から分けます。

## What to include / 非公開窓口へ送る内容

After a private channel is established, include the affected yoke revision, macOS and CLI versions, impact, and a minimal reproduction using fictional data. Redact credentials and unrelated source code. Test only against systems and data you control.

非公開の窓口が確立した後で、yokeの版・macOS/CLIの版・影響・架空のデータでの最小再現を送ってください。認証値や無関係のソースは除いてください。確認は自分が管理する環境とデータで行ってください。

## Supported code / 対象

Security fixes target the current main branch and current release. Old development snapshots are not maintained separately. There is no guaranteed response deadline. Ordinary usage bugs belong in the normal [bug report](https://github.com/nt-718/yoke/issues/new?template=bug_report.yml).

修正対象は現在のmainと現行リリースです。古い開発スナップショットは個別には保守しません。応答期限の保証はありません。通常の操作上の不具合は [不具合報告](https://github.com/nt-718/yoke/issues/new?template=bug_report.yml) を利用してください。
