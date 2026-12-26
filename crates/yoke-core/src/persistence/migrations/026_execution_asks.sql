-- yoke schema v26. 人に決めてもらうこと（DEC-20261226-hand-off）。
-- ask_json：承認を求める工程の担当が、結果と一緒に出す（問い・おすすめ・理由・引き換え・質問・開くもの。domain/ask.rs の Ask）。
-- 承認を求めない工程と、v25 までの成果物は NULL。
ALTER TABLE execution_artifacts ADD COLUMN ask_json TEXT;
-- note：進め方の承認に人が添えた一言。まとめ役と担当へ言葉のまま渡す。reason はまとめ役が書いた理由（却下なら人の理由）
ALTER TABLE execution_plans ADD COLUMN note TEXT NOT NULL DEFAULT '';
