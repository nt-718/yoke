use super::*;

impl Core {
    /// 保持期間。rawは既定30日、日別投影/サンプルは180日。receiptは整理時にwatermarkを確定してから消す。
    pub fn run_retention(&self) -> Result<Value> {
        let raw_days = self
            .setting("retentionRawDays")
            .and_then(|v| v.as_i64())
            .unwrap_or(30);
        let daily_days = self
            .setting("retentionDailyDays")
            .and_then(|v| v.as_i64())
            .unwrap_or(180);
        let raw_cut = ts(&(now() - chrono::Duration::days(raw_days)));
        let daily_cut = ts(&(now() - chrono::Duration::days(daily_days)));
        let tz = self.timezone();
        let daily_cut_day =
            crate::domain::period::local_day_of(tz, now() - chrono::Duration::days(daily_days))
                .to_string();
        let res = self.db.tx(|tx| {
            // 投影済みcheckpointを残す
            let checkpoint: Value = json!({ "rawBefore": raw_cut, "dailyBefore": daily_cut, "at": now_str(),
                "seriesTotals": tx.query_row("SELECT count(*), coalesce(sum(local_total),0) FROM usage_series", [], |r| Ok(json!({ "series": r.get::<_, i64>(0)?, "sum": r.get::<_, f64>(1)? })))? });
            tx.execute(
                "INSERT INTO projection_checkpoints(projection_id, checkpoint_json, updated_at) VALUES('retention', ?1, ?2) ON CONFLICT(projection_id) DO UPDATE SET checkpoint_json=excluded.checkpoint_json, updated_at=excluded.updated_at",
                params![checkpoint.to_string(), now_str()],
            )?;
            let raw = tx.execute("DELETE FROM observations WHERE received_at < ?1", [&raw_cut])?;
            let samples = tx.execute("DELETE FROM usage_samples WHERE observed_at < ?1", [&daily_cut])?;
            let rollups = tx.execute("DELETE FROM daily_rollups WHERE day < ?1", [&daily_cut_day])?;
            tx.execute("DELETE FROM quota_snapshots WHERE observed_at < ?1", [&daily_cut])?;
            // receiptを消す前にsource別のwatermarkを確定
            tx.execute(
                "INSERT INTO replay_watermarks(source_key, observed_before, updated_at)
                 SELECT source_key, max(observed_at), ?2 FROM ingest_receipts WHERE received_at < ?1 GROUP BY source_key
                 ON CONFLICT(source_key) DO UPDATE SET observed_before=max(observed_before, excluded.observed_before), updated_at=excluded.updated_at",
                params![daily_cut, now_str()],
            )?;
            let receipts = tx.execute("DELETE FROM ingest_receipts WHERE received_at < ?1", [&daily_cut])?;
            tx.execute("DELETE FROM plans WHERE expires_at < ?1", [&now_str()])?;
            tx.execute("DELETE FROM operation_requests WHERE updated_at < ?1", [&raw_cut])?;
            tx.execute("DELETE FROM quarantined_events WHERE received_at < ?1", [&raw_cut])?;
            Ok(json!({ "observations": raw, "samples": samples, "rollups": rollups, "receipts": receipts }))
        })?;
        // チャットに添付した画像（DEC-20261128-chat-image-input）：7日より古く、稼働中でないセッションのもの
        let mut res = res;
        res["attachmentDirs"] = json!(self.prune_attachments());
        Ok(res)
    }
}
