-- yoke schema v19. 自動化の GitHub の確認（DEC-20261208-scheduled-tasks-and-pr-checks）。
-- trigger_kind は列の CHECK を変えないため、GitHub の確認も 'schedule'（next_fire_at の時刻で動くもの）に入れる。
-- poll_json：最後の確認の結果 {at, okAt, ok, count, error}（画面に出す。okAt は最後に成功した確認の時刻）。
ALTER TABLE automations ADD COLUMN poll_json TEXT;

-- 確認で見つけた1件（例: レビュー依頼の PR「owner/repo#12」）ごとの記録。
-- round は一覧に現れた回（消えて戻ると1つ進む）、fired_round は実行した回。
CREATE TABLE automation_items (
  automation_id TEXT NOT NULL REFERENCES automations(id),
  item_key TEXT NOT NULL,
  round INTEGER NOT NULL DEFAULT 1 CHECK(round >= 1),
  fired_round INTEGER NOT NULL DEFAULT 0 CHECK(fired_round >= 0),
  first_seen_at TEXT NOT NULL,
  last_seen_at TEXT NOT NULL,
  PRIMARY KEY (automation_id, item_key)
);
