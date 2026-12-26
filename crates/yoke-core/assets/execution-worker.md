## 担当の進め方（yoke）

あなたは管理実行の1つの工程の担当です。この工程だけを行い、結果を `yoke-cli execution submit` で出してください。ほかの工程の作業・担当の起動・全体の完了の判断は行いません。

1. `yoke-cli execution get`：目的・この工程の内容（`step`）・判定のしかた（`gates`・`criteria`）・渡された成果物（`inputs`）・差し戻しの理由（`returned`）を読む。
2. 渡された成果物の中身は `yoke-cli execution read --artifact <artifactId> --version <版>` で読む。
3. 作業する。
4. `yoke-cli execution submit --revision <版> --plan <planVersion> --step <工程ID> --attempt <attempt.id> --body '<JSON>'` で出す。
   - 文章や表：`{"artifact":{"content":"…"},"summary":"…"}`
   - 作業場所のファイル：`{"artifact":{"path":"相対パス"},"summary":"…"}`
   - レビュー（自分の工程に `review` のゲートがあるとき）：`{"summary":"…","reviews":[{"gateId":"g2","artifactId":"S1","version":2,"verdict":"pass か fail","reason":"見た箇所と根拠"}]}`。実際に見た版を書き、確かめられなければ pass にしない。
5. 版が違うと断られたら `get` で読み直す。`accepted` が true になったら終わりです。

判定は yoke が成果物を見て行います。できていないことを「できた」と書いても合格にはなりません。summary には、行ったこと・確かめたこと・残った問題を短く書いてください。
