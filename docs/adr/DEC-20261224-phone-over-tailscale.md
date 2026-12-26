---
status: accepted
date: 2026-12-24
related: [DEC-20261130-wording-and-visuals, DEC-20261130-chat-approvals-questions, DEC-20261224-phone-remote]
---

# DEC-20261224-phone-over-tailscale：スマホの画面は Tailscale で届ける

## Context and Problem Statement

スマホの画面（DEC-20261224-phone-remote）は `127.0.0.1` だけで待つため、この Mac の中のブラウザからしか開けない。ユーザーはデモを見たうえで、届け方に Tailscale を選んだ（2026-12-24：「Tailscaleにします。」）。

承認に答えられることは、この Mac でコマンドを実行できることと同じ。届け方を足すときも、登録した自分の端末のほかに口を開かない。

## Decision Drivers

- 外出先からも、暗号化された通信で開ける
- インターネットには公開しない
- 人が入れた Tailscale の設定を、yoke が黙って変えない

## Considered Options

- 人が `tailscale serve` を実行し、yoke は状態を読んで手順と QR を出す（採用）
- yoke が `tailscale serve` を実行する
- yoke が Tailscale の IP アドレスで直接待つ
- 家の Wi-Fi だけで使う
- 外出先は Claude Code 公式の Remote Control、家では yoke を使う

## Decision Outcome

採用：「人が `tailscale serve` を実行し、yoke は状態を読んで手順と QR を出す」。理由：受信口を `127.0.0.1` のまま変えずに、https と自分の端末だけへの限定を Tailscale に任せられるため。

**手順（設定の「スマホ」）**：①Mac とスマホに Tailscale を入れて同じアカウントでログインする、②Mac のターミナルで `tailscale serve --bg 47615` を実行する、③この Mac の名前を「スマホで開く名前」に入れる。終わった段には ✓ を付け、すべて済んだら開く場所だけを出す。ウィンドウに戻ったときに確かめ直す。

**状態は読むだけ**：`tailscale status --json --peers=false` と `tailscale serve status --json` を引数配列で呼び、つながっているか・この Mac の名前・yoke のポートが開いているかだけを取り出す。利用者名とほかの端末は画面へ渡さない。読めないときは「確かめられませんでした」と出し、つながっていない扱いにしない。すでに別のものを開いているときは、コマンドを実行すると置き換わることを先に知らせる。

**受ける名前は人が決める**：見つけた名前は「この名前で開く」を押すまで使わない（設定 `remotePublicHost`）。その名前の https のページからの要求だけを受ける。

**QR**：「スマホを登録」を押すと、登録の画面を開く QR を合言葉と並べて出す。中身は `https://<名前>/#/pair/<合言葉>`。`#` の後ろは要求に載らず、スマホの画面は読んだらすぐに場所の欄から消す。QR を読んだだけでは登録されず、4桁の番号を確かめて Mac で「登録する」を押すのは変わらない。

**インターネットへの公開は断る**：Tailscale は、Funnel を通った要求に `Tailscale-Funnel-Request` を付け、送り手が付けたものは消す。このヘッダーがある要求は、登録した端末でもすべて断る。Funnel が yoke に向いていれば、設定に赤で出す。

**あわせて直したこと**：スマホの一覧と会話の見出しで、質問・計画の確認を「承認待ち」と分け、ツールの名前ではなく聞かれていること（質問の文・計画の見出し）を出す。

**互換性**：DB の変更はない。IPC は `remote_tailscale` を足し、`remote_status` の `offer` に `qr` を足した。依存に `qrcodegen` 1.8（MIT、依存なし）を足した。

### Consequences

- 良い点：外出先からも開け、通信は https になる。Cookie に Secure が付く。
- 良い点：ルーターの設定や証明書の用意が要らない。
- 悪い点：Tailscale のアカウントと、Mac・スマホへの導入が要る。接続の仲介は Tailscale に頼る。
- 悪い点：HTTPS の証明書を取ると、Mac の名前が公開の証明書の記録に載り、消せない。Mac の名前には持ち主の名前が入りやすいので、コマンドの下に、載る名前と先に変えられることを常に出す。
- 悪い点：同じ Tailscale のネットワークにいる他人の端末からも、登録の画面までは開ける。使うには登録が要る。

### Confirmation

- unit（Rust）：`domain/tailscale.rs`（つながっていない・開いていない・別のもの・yoke・Funnel・`--bg` なし・読めない形）、`domain/remote.rs`（QR の絵が元のマスと一致すること）、`adapters/remote.rs`（Funnel を通った要求を断ること）。
- 結合（偽の `tailscale`）：`phone_link_reads_tailscale_without_changing_it`（呼ぶのが読む操作だけであること、利用者名を渡さないこと、名前を入れると QR が出ること）。`phone_sees_answers_and_sends_after_registration`（一覧に質問の文が出ること）。
- vitest：`src/mobile/model.test.ts`（QR の場所の読み取り、状態の名前）。
- 画面（ヘッドレス Chrome、架空のデータ）：Tailscale Serve と同じ形の中継（https・HTTP/2、`Host` はそのまま）を手元に立て、設定に出た QR を画像から読み取り、登録・一覧・承認まで通した。Funnel のヘッダーを付けると、登録済みの端末でも断ることも見た。設定のカードは IPC を差し替え、7つの状態と、英語・明るい配色で見た。
- 実アプリ（別の識別子のデバッグビルド、分けたデータ）：決めた名前では画面のファイルを配り、違う名前・Funnel のヘッダーのある要求・未登録の操作は断る。
- 実機（2026-12-24、Tailscale 1.106.7・Android のスマホ・試用版の yoke・架空のデータ）：ユーザーが設定のカードで名前を入れ、QR から登録し、一覧と会話を開き、新しい作業の開始・指示の送信・承認（許可）・計画の承認まで行った（操作の記録で確認）。https の証明書は有効で、未登録の操作は 401。1語だけの依頼で新しい作業が起動の直前に止まり、先に断るよう直した（DEC-20261224-phone-remote）。済んだ段の ✓ が WebKit で出ず、直した。

## Pros and Cons of the Options

### yoke が `tailscale serve` を実行する

- 良い点：手順が1つ減る。
- 悪い点：人の設定を変える。ほかのものを開いていれば置き換えてしまい、最初の HTTPS の許可は結局ブラウザで人がする。

### yoke が Tailscale の IP アドレスで直接待つ

- 悪い点：ブラウザからは http になり、`127.0.0.1` のほかでも待つことになる。

### 家の Wi-Fi だけで使う

- 悪い点：外出先で使えない。http のままでは鍵を盗み見られ、https には自前の証明書をスマホに信頼させる設定が要る。

### 外出先は公式の Remote Control、家では yoke を使う

- 悪い点：画面が2つに分かれ、外出先で yoke の一覧と新しい作業を使えない。

## More Information

- 確かめた公式の資料（2026-12-24）：[tailscale serve](https://tailscale.com/docs/reference/tailscale-cli/serve)・[Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve)・[Enabling HTTPS](https://tailscale.com/docs/how-to/set-up-https-certificates)・[Tailscale CLI](https://tailscale.com/docs/reference/tailscale-cli)。Funnel のヘッダー・`Host` の扱い・JSON の形は、[公開されているソース](https://github.com/tailscale/tailscale)（`ipn/ipnlocal/serve.go`・`ipn/serve.go`・`ipn/ipnstate/ipnstate.go`）で確かめた。

### Unverified Points and Constraints

- 本物の Tailscale で確かめた状態は、開いていない・yoke が開いている、の2つ。切れている・別のものを開いている・Funnel は、公開されているソースに合わせた偽の出力で確かめた。
- iPhone（iOS の Safari）では確かめていない。実機での質問への回答・中断・終了と、携帯の回線からの利用も、操作の記録では確かめていない。
- 開くポートは 443 だけ。別のポート（`--https=8443` など）で開いた場所からは使えない。
- Funnel のヘッダーは Tailscale が付ける。ほかの中継でインターネットに公開した場合は、`Host` が決めた名前と違うことで断る。
