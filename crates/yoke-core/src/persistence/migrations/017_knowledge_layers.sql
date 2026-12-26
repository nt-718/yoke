-- yoke schema v17. 知識の「常に渡す」と渡し方（DEC-20261205-layered-knowledge）
-- auto_apply=1：範囲（個人＝yoke共通・プロジェクト・タスク）のセッションに、エージェントの選択がなくても渡す
ALTER TABLE knowledge_items ADD COLUMN auto_apply INTEGER NOT NULL DEFAULT 0 CHECK(auto_apply IN (0,1));
-- always＝全文を起動時の指示へ、on_demand＝セッション専用のスキル（名前と説明だけが文脈に入る）
ALTER TABLE knowledge_items ADD COLUMN delivery TEXT NOT NULL DEFAULT 'always' CHECK(delivery IN ('always','on_demand'));
-- 必要なときだけ渡すときの「使う場面」（スキルの説明）
ALTER TABLE knowledge_items ADD COLUMN use_when TEXT;
