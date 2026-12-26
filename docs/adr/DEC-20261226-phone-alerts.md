---
status: accepted
date: 2026-12-26
amends: [DEC-20261224-phone-remote]
related: [DEC-20261125-notifications, DEC-20261130-chat-approvals-questions, DEC-20261224-phone-over-tailscale, DEC-20261226-phone-fewer-taps]
---

# DEC-20261226-phone-alerts：答えを待っている会話を、スマホに通知する

## Context and Problem Statement

ユーザーの指示（2026-12-26）：スマホの画面の次の候補（実機での確認・差分の表示・対応待ちの通知）から「価値が大きそうなところから。」。

DEC-20261224-phone-remote の画面は、開いている間しか対応待ちが分からない。席を離れている間に承認や質問が来ると、気づくまでエージェントが止まる。止まっている時間そのものを減らせるので、3つの中から通知を選んだ。

確認した環境：Chrome（macOS、ヘッドレス）と、その通知のサーバー（Google の FCM）。iPhone・iPad は、ホーム画面に追加した画面だけが通知を受け取れる（iOS 16.4 から。WebKit の案内）。ホーム画面の画面と Safari は、保存する場所が分かれている。

## Decision Drivers

- 画面を閉じていても気づける
- 外へ渡すものを最小にし、途中のサーバーに中身を読ませない
- 承認は、全文を読んでから人が答える（DEC-20261130-chat-approvals-questions・DEC-20261224-phone-remote）
- Mac の前で答えているときは鳴らさない

## Considered Options

- Web Push：ブラウザの標準の通知（採用）
- 外の通知サービス（ntfy など）を使う
- 中身のない Web Push（来たことだけを知らせる）

## Decision Outcome

採用：「Web Push：ブラウザの標準の通知」。理由：アプリも別の会社の契約も要らず、中身を端末だけが読める形で送れるため。

**オン・オフ**：既定はオフ。スマホの一覧の「通知」で、その端末だけオンにする。オンにしたときに確かめの通知を1つ送り、送れなければオンにしない。Mac の設定には、オンの端末に「通知オン」と出す。

**知らせるとき**：承認・質問・計画の確認・入力待ちになって、20秒たっても答えがないとき。同じ会話の通知は1つにまとめる。応答の終了とエラーは知らせない。アシスタントは、スマホの一覧に出ないので知らせない。

**出すもの**：種類（承認待ち・質問など）とタスク名だけ。ロック画面にも出るので、コマンド・質問の文・会話は入れない。はじめの案では「対応待ちがあります」だけを勧めたが、どの作業かが開かなくても分かるので、種類とタスク名を出す（ユーザーの決定、2026-12-26）。通知からは許可できず、押すと会話が開く。画面を開くと、残っている通知を消す。

**外へ渡すもの**：中身は端末のブラウザの鍵で暗号化する（RFC 8291）。通知のサーバーに分かるのは、送った時刻・大きさ・送り先と、Mac の IP アドレス。送り手の連絡先には、個人のものではない決まった文字列を入れる。「アプリ自身はユーザーデータをクラウドへ送信しない」（docs/00）に、人がオンにした端末への通知という例外を足す。

**送り先を絞る**：送り先の URL は端末が決めるので、ブラウザの通知のサーバー（Apple・Google・Mozilla・Microsoft）の https だけを受ける。Mac からほかの場所へ送らせない。送るのは `/usr/bin/curl` で、送り先と署名は標準入力で渡す。

**鍵**：署名の鍵は端末ごとに作り、送り先と一緒に `remote_devices.push_json` に置く。やめる・解除する・送り先がなくなると消す。

**口**：許可表に `push_state`（読むだけ）・`push_on`・`push_off` を足す。どの端末かは鍵で決まり、ほかの端末のことは読めず、変えられない。配るファイルに、通知を受ける部品（`/phone-sw.js`）・ホーム画面の情報・アイコンの4つを足す。

**iPhone**：ホーム画面から開くまでは、受け取れない理由と手順を出す。保存する場所が分かれているので、ホーム画面の yoke で登録し直す。

**互換性**：DB は schema v24（`remote_devices` に1列を足す）。依存に p256・aes-gcm・hkdf（純 Rust、MIT か Apache-2.0）を足す。

### Consequences

- 良い点：画面を閉じていても、止まっていることに気づける。
- 良い点：中身は、途中のサーバーには読めない。
- 悪い点：通知を使う間は、対応待ちがあった時刻と Mac の IP アドレスが、Apple・Google などに分かる。
- 悪い点：バックアップにも、送り先と署名の鍵が入る。これを持つ人は、その端末に yoke を名乗る通知を送れる（承認や操作はできない）。
- 悪い点：Mac のスリープ中と yoke の終了中は届かない（DEC-20261202-no-daemon-no-search）。

### Confirmation

- unit（Rust）：`sealing_matches_the_rfc_example`（RFC 8291 の付録 A と完全に一致）、`the_signature_is_for_one_server_and_expires`、`only_browser_push_servers_are_accepted`、`broken_browser_keys_are_refused`、`allowed_methods_are_exactly_these`、`only_the_phone_page_and_its_assets_are_served`。
- 結合（実際の HTTP と fixture CLI、送る所だけ差し替え）：`phone_is_told_only_about_what_still_waits`（すぐ答えたもの・アシスタントは送らない、中身は種類とタスク名だけ、送れなければオンにしない、なくなった送り先・やめる・解除で消える）。
- vitest：`src/mobile/model.test.ts`（受け取れる開き方の見分け・鍵の形）。
- 端から端まで：本体のコード、ビルドした画面、ヘッドレスの Chrome、本物の Google の通知のサーバーで、登録 → オン → 確かめの通知 → 承認待ちの通知 → 会話が開く → 残りの通知が消える → やめる、を通した（架空のタスク。待つ時間は1秒に縮め、押す操作はイベントで代えた）。
- 画面：オフ・オン・iPhone の案内・止められているとき、の4つ（日本語・暗い配色・幅390、英語・明るい配色・幅375。iPhone と止められた状態は、ブラウザの値を差し替えて作った）。

## Pros and Cons of the Options

### 外の通知サービス（ntfy など）を使う

- 良い点：iPhone でも、ホーム画面への追加が要らない。
- 悪い点：別のアプリが要る。中身が別の会社に渡る。

### 中身のない Web Push

- 良い点：暗号化が要らず、渡すものが最も少ない。
- 悪い点：どの作業か分からず、押しても会話を開けない。

## More Information

- 変更する判断：DEC-20261224-phone-remote の「通知は、スマホの画面にない」

### Unverified Points and Constraints

- 実機のスマホ（Android・iPhone）では確かめていない。Apple・Mozilla・Microsoft の通知のサーバーにも送っていない。
- 本物の通知を指で押す操作は、確かめていない。
- iPhone で通知を断ると、もう一度聞けない。スマホの設定から許す。
- 時間（20秒）と種類は変えられない。
