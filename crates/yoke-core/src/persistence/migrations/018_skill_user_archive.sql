-- yoke schema v18. スキルのアーカイブを人が決めたかどうか（DEC-20261208-archive-skills）。
-- 1 のものは読み直し（skill_scan）で原本が見つかっても一覧へ戻さない。
-- 0 のアーカイブは「原本なし」「登録したフォルダの解除」によるもので、従来どおり読み直しで戻る。
ALTER TABLE skills ADD COLUMN user_archived INTEGER NOT NULL DEFAULT 0 CHECK(user_archived IN (0,1));
