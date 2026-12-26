use super::*;

impl Core {
    pub fn attention_dismiss(&self, id: &str) -> Result<()> {
        // 受信箱の表示を消すだけ。CLI側の承認状態は変えない。
        self.db.with(|c| {
            c.execute("UPDATE attention_requests SET state='dismissed', dismissed_at=?2 WHERE id=?1 AND state='open'", params![id, now_str()])?;
            Ok(())
        })?;
        self.emit("attention", None);
        Ok(())
    }

    pub fn attention_list(&self, include_closed: bool) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT a.id, a.run_id, a.native_request_id, a.kind, a.state, a.summary, a.turn_id, a.weak, a.created_at, a.resolved_at, a.dismissed_at,
                        r.session_id, r.adapter, r.process_state, s.title AS session_title, t.id AS task_id, t.title AS task_title, p.display_name AS project_name
                 FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE (?1 OR a.state='open') ORDER BY a.state='open' DESC, CASE a.kind WHEN 'approval' THEN 0 WHEN 'input' THEN 1 WHEN 'error' THEN 2 ELSE 3 END, a.created_at DESC LIMIT 300",
                [include_closed],
            )
        })
    }

    /// 開いている承認・入力の要求を、プロジェクト・CLI で絞って返す（ダッシュボードの「対応待ち」の件数と一覧。DEC-20261212-dashboard-waiting-consistency）。
    /// 件数はこの長さを使うので、件数を切り詰める LIMIT は付けない。
    pub fn attention_open_filtered(
        &self,
        project: Option<&str>,
        adapter: Option<&str>,
    ) -> Result<Vec<Value>> {
        self.db.with(|c| {
            query_json(
                c,
                "SELECT a.id, a.run_id, a.native_request_id, a.kind, a.state, a.summary, a.turn_id, a.weak, a.created_at, a.resolved_at, a.dismissed_at,
                        r.session_id, r.adapter, r.process_state, s.title AS session_title, t.id AS task_id, t.title AS task_title, p.display_name AS project_name
                 FROM attention_requests a JOIN runs r ON r.id=a.run_id JOIN sessions s ON s.id=r.session_id JOIN tasks t ON t.id=s.task_id JOIN projects p ON p.id=t.project_id
                 WHERE a.state='open' AND a.kind IN ('approval','input') AND (?1 IS NULL OR t.project_id=?1) AND (?2 IS NULL OR r.adapter=?2)
                 ORDER BY CASE a.kind WHEN 'approval' THEN 0 ELSE 1 END, a.created_at DESC",
                params![project, adapter],
            )
        })
    }
}
