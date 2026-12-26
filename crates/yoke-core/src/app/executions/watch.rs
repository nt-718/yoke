//! だれも動かしていないのに進んでいない作業を見つけて、人に知らせる（DEC-20261226-hand-off）。
//! 会話の文面では判断しない。応答が終わったこと・状態が変わらないこと・次にできる操作だけを見る。

use super::*;
use crate::domain::activity;
use crate::domain::types::ActivityState;
use std::time::Duration;

/// 応答が終わってから、止まったと見るまで。担当の提出の後に yoke が声をかけ直す間は、止まったとは言わない
#[cfg(not(test))]
const SETTLE: Duration = Duration::from_secs(8);
#[cfg(test)]
const SETTLE: Duration = Duration::from_millis(1500);

impl Core {
    fn run_idle(&self, run: &str) -> bool {
        self.supervisor.is_live(run)
            && self
                .activity
                .lock()
                .get(run)
                .is_some_and(|a| activity::effective_activity(a) == ActivityState::ResponseFinished)
    }

    /// まとめ役・担当が応答を終えた。少し待っても先へ進んでいなければ知らせる
    pub(crate) fn execution_watch(&self, run_id: &str) {
        let Some(core) = self.try_arc() else { return };
        let Ok(Some(id)) = self.execution_of_run(run_id) else {
            return;
        };
        let run = run_id.to_string();
        let token = {
            let mut m = self.exec_watch.lock();
            let t = m.entry(run.clone()).or_insert(0);
            *t += 1;
            *t
        };
        std::thread::spawn(move || {
            let seq = |c: &Core| c.db.with(|c| Ok(Exec::load(c, &id)?.last_seq)).ok();
            let mut before = seq(&core);
            loop {
                std::thread::sleep(SETTLE);
                // 次の応答が始まったら、その終わりで見直す
                if core.exec_watch.lock().get(&run) != Some(&token) || !core.run_idle(&run) {
                    return;
                }
                let now = seq(&core);
                if now.is_none() || now == before {
                    break;
                }
                before = now;
            }
            if let Err(e) = core.execution_tell_stopped(&id, &run) {
                log::warn!("handed-off work check failed: {e:?}");
            }
        });
    }

    fn execution_tell_stopped(&self, id: &str, run: &str) -> Result<()> {
        let v = self.execution_get(&Caller::Human, id)?;
        if v["parentRunId"].as_str() == Some(run) && lead_should_move(&v) {
            let seq = v["lastSeq"].as_i64().unwrap_or(0);
            self.exec_idle.lock().insert(id.into(), seq);
        }
        let Some(row) = self
            .executions_waiting()?
            .into_iter()
            .find(|r| r["id"].as_str() == Some(id))
        else {
            return Ok(());
        };
        let mine = match row["waitingFor"].as_str() {
            Some("lead") => row["parentRunId"].as_str() == Some(run),
            Some("worker") => row["step"]["runId"].as_str() == Some(run),
            _ => false,
        };
        if mine {
            let task = row["taskId"].as_str().unwrap_or("").to_string();
            self.exec_changed(id, &task);
            self.notify_person(&task, &row);
        }
        Ok(())
    }

    /// 始める前の質問が残っている作業のまとめ役へ、人が返事を送った
    pub(crate) fn execution_answered(&self, run_id: &str) {
        let Ok(Some(id)) = self.execution_of_run(run_id) else {
            return;
        };
        let Ok(e) = self.db.with(|c| Exec::load(c, &id)) else {
            return;
        };
        if e.state == ExecState::AwaitingInput && e.parent_run_id.as_deref() == Some(run_id) {
            self.exec_answered.lock().insert(id, e.last_seq);
        }
    }

    /// 返事を読んで直している間は、返事を待っているとは言わない。直さずに応答を終えたら、また待つ
    pub(super) fn answer_in_hand(&self, id: &str, run: Option<&str>, last_seq: i64) -> bool {
        self.exec_answered.lock().get(id) == Some(&last_seq)
            && run.is_some_and(|run| {
                self.activity
                    .lock()
                    .get(run)
                    .is_some_and(|a| activity::effective_activity(a) == ActivityState::Working)
            })
    }

    /// まとめ役が止まっていれば、その理由（分かるのは、同時に動かせる数の上限だけ）
    pub(super) fn lead_stopped(&self, id: &str, run: Option<&str>, last_seq: i64) -> Option<Value> {
        let run = run?;
        if self.exec_idle.lock().get(id) != Some(&last_seq) || !self.run_idle(run) {
            return None;
        }
        let limit = self.live_run_limit();
        Some(json!({ "kind": "lead", "runId": run, "limit": limit }))
    }
}

/// まとめ役が動く番か。担当の作業中・人の判断待ちなら、止まっていてよい
fn lead_should_move(v: &Value) -> bool {
    matches!(v["state"].as_str(), Some("drafting" | "ready" | "running"))
        && !v["nextActions"].as_array().into_iter().flatten().any(|a| {
            matches!(
                a["action"].as_str(),
                Some("wait" | "wait_for_resume" | "ask_user")
            )
        })
}

pub(super) fn lead_title(limit: Option<u64>) -> String {
    match limit {
        Some(n) => trf!(
            "同時に動かせるセッションの上限（{n}）に達して、次の担当に頼めません",
            "The limit of {n} running sessions is reached, so the next worker can't start"
        ),
        None => tr!(
            "まとめ役が、次に進まないまま止まっています",
            "The lead stopped without moving on"
        )
        .into(),
    }
}
