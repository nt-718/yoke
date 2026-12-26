// runごとに使える機能（DEC-20261212-feature-based-ui）。Rust の session_list が起動時の能力から決めて `features` に入れる。
// 画面は CLI の名前（adapter）ではなく、この値で機能を出し分ける。
export type RunFeatures = {
  /** 会話を「再開」できる */
  resume: boolean;
  /** 画像のほかにファイル（CSV・テキスト・PDF など）を添付できる */
  fileAttachments: boolean;
  /** 入力欄の @ でサブエージェントを候補に出せる */
  subagentMentions: boolean;
  /** 応答の終わりを観測でき、自動化・yoke-cli から依頼を送れる */
  sendPrompt: boolean;
};
