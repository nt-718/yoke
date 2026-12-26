//! チャットからの権限モードの切り替え（Claude Codeのみ）。
//! 現在のモードは、CLIが知らせたモード（OTLP logs の `permission_mode_changed`。DEC-20261202-confirm-mode-switch）か、
//! 会話ログ（トランスクリプト）の最後の `permission-mode` 行・依頼の行の `permissionMode` から知る。
//! 2.1.332 では、Shift+Tab や計画の承認でモードが変わっても会話ログにすぐには行が書かれない（あとでまとめて書かれる）。
//! そのため、CLIが知らせたモード（と、計画の承認の hook のモード。DEC-20261202-plan-approval-in-chat）を、会話ログにモードの行が増えるまで使う。
//! 会話ログがまだなければ hook の `permission_mode`、それもなければ起動引数の `--permission-mode` を表示にだけ使う。
//! 切り替えは Shift+Tab（実行中に切り替える公式の手段はこれだけ）を **1回押すごとに着地を確かめ**、
//! 目的のモードに着くまで繰り返す（循環に `auto` が入っているかは外から分からないため）。
//! モードの変化を受け取れないセッション（トークン計測がオフ・更新前に起動）では、着地を確かめられないので切り替えない。メモリのみ。

use super::Core;
use crate::adapters::otlp;
use crate::domain::permission_mode::{self as pm, Blocked};
use crate::domain::task_launch::launched_effort;
use crate::domain::types::Adapter;
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

/// Shift+Tab のエスケープシーケンス
const SHIFT_TAB: &[u8] = b"\x1b[Z";
/// 1回押してから、着地が分かるのを待つ上限と間隔（モードの変化は0.5秒ごとにまとめて届く）
const SETTLE_MAX: Duration = Duration::from_millis(2500);
const POLL: Duration = Duration::from_millis(100);
/// モードの変化を受け取れるセッションか（起動時に OTLP logs の送り先を yoke にした）
const LIVE_SIGNAL_ENV: &str = "OTEL_LOGS_EXPORTER";

/// CLIが知らせた今のモード
#[derive(Debug, Clone)]
pub struct LiveMode {
    mode: String,
    /// 知らせを受けたときに会話ログでモードを読んだ行の数（行が増えたら会話ログの方が新しい）
    rows: Option<u64>,
    /// 受けたモードの変化の通し番号の最大（遅れて届いた古い知らせを使わない）
    seq: Option<i64>,
    /// 最後の変化の前のモード（切り替えで押した1回による変化かを見分ける。hook はNone）
    from: Option<String>,
}

/// 確かめられた現在のモード
struct Verified {
    mode: String,
    source: &'static str,
    /// CLIが知らせた変化の前のモード（source = live のとき）
    from: Option<String>,
}

struct RunMode {
    adapter: Adapter,
    argv: Vec<String>,
    /// モードの変化を受け取れる
    live_signal: bool,
}

impl Core {
    /// hook で観測したモード（会話ログがないときの表示用）
    pub(crate) fn note_permission_mode(&self, run_id: &str, mode: Option<&str>) {
        let Some(m) = mode.and_then(pm::normalize) else {
            return;
        };
        self.hook_modes
            .lock()
            .insert(run_id.to_string(), m.to_string());
        self.emit("sessionMode", Some(run_id));
    }

    /// CLIが知らせたモード（モードの変化のイベント、計画の承認の hook）。`seq` はイベントの通し番号、`from` は変化の前のモード（hook はどちらもNone）
    pub(crate) fn note_live_mode(
        &self,
        run_id: &str,
        mode: Option<&str>,
        seq: Option<i64>,
        from: Option<&str>,
    ) {
        let Some(m) = mode.and_then(pm::normalize) else {
            return;
        };
        // 知らせより前に書かれた行を読み込んでから数える（それより後の行は、知らせ以降のモードを表す）
        let rows = self.transcript_permission_mode(run_id).map(|(_, r)| r);
        {
            let mut all = self.live_modes.lock();
            let prev_seq = all.get(run_id).and_then(|l| l.seq);
            if let (Some(n), Some(p)) = (seq, prev_seq)
                && n <= p
            {
                return;
            }
            all.insert(
                run_id.to_string(),
                LiveMode {
                    mode: m.to_string(),
                    rows,
                    seq: seq.or(prev_seq),
                    from: from.and_then(pm::normalize).map(str::to_string),
                },
            );
        }
        self.emit("sessionMode", Some(run_id));
    }

    /// 計画の承認（ExitPlanMode の実行後の hook）で知ったモード。端末・チャットのどちらで答えても届く（DEC-20261202-plan-approval-in-chat）
    pub(crate) fn note_plan_exit_mode(&self, run_id: &str, mode: Option<&str>) {
        self.note_live_mode(run_id, mode, None, None);
    }

    /// OTLP logs：権限モードの変化だけを読む（ほかのイベントは捨てる。DEC-20261202-confirm-mode-switch）
    pub(crate) fn ingest_otlp_logs(&self, run_id: &str, body: &[u8]) -> Result<()> {
        let changes = otlp::decode_mode_changes(body).map_err(AppError::validation)?;
        // 出典とrunの対応を確かめる（別runのトークンで送られたデータを混ぜない）
        if changes.iter().any(|c| c.run.as_deref() != Some(run_id)) {
            return Err(AppError::validation(tr!(
                "OTLPのyoke.run_idが送信元runと一致しません",
                "yoke.run_id in OTLP doesn't match the sending run"
            )));
        }
        for c in changes {
            self.note_live_mode(run_id, Some(&c.to), c.seq, c.from.as_deref());
        }
        Ok(())
    }

    fn run_mode(&self, run_id: &str) -> Result<RunMode> {
        let (adapter, argv, integration) = self.db.with(|c| {
            c.query_row(
                "SELECT adapter, argv_public_json, integration_json FROM runs WHERE id=?1",
                [run_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .map_err(|_| {
                AppError::not_found(tr!("セッションが見つかりません", "Session not found"))
            })
        })?;
        let argv: Vec<String> = argv
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let integration: Value = integration
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let live_signal = integration["envKeys"]
            .as_array()
            .is_some_and(|a| a.iter().any(|k| k == LIVE_SIGNAL_ENV));
        Ok(RunMode {
            adapter: if adapter == "claude_code" {
                Adapter::ClaudeCode
            } else {
                Adapter::Codex
            },
            argv,
            live_signal,
        })
    }

    /// 確かめられた現在のモードと出どころ。CLIが知らせたモードを、会話ログにモードの行が増えるまで使う
    fn verified_mode(&self, run_id: &str) -> Option<Verified> {
        let t = self.transcript_permission_mode(run_id);
        let rows = t.as_ref().map(|(_, r)| *r);
        if let Some(l) = self.live_modes.lock().get(run_id)
            && l.rows == rows
        {
            return Some(Verified {
                mode: l.mode.clone(),
                source: "live",
                from: l.from.clone(),
            });
        }
        t.and_then(|(m, _)| m)
            .as_deref()
            .and_then(pm::normalize)
            .map(|m| Verified {
                mode: m.to_string(),
                source: "transcript",
                from: None,
            })
    }

    /// 画面に出す現在のモードと、切り替えられるか
    pub fn session_mode_get(&self, run_id: &str) -> Result<Value> {
        let rm = self.run_mode(run_id)?;
        // modelSwitch：`/model <別名>`（MODEL_ALIASES は Claude Code の別名）で切り替えられるか。
        // 画面はこの値でモデルの選択を出す（CLIの名前で分けない。DEC-20261212-model-picker-when-switchable）
        if rm.adapter != Adapter::ClaudeCode {
            return Ok(json!({ "supported": false, "modelSwitch": false }));
        }
        let verified = self.verified_mode(run_id);
        let hook = self.hook_modes.lock().get(run_id).cloned();
        let (mode, source) = match (&verified, hook, pm::initial_mode(&rm.argv)) {
            (Some(v), _, _) => (Some(v.mode.clone()), v.source),
            (None, Some(m), _) => (Some(m), "hook"),
            (None, None, Some(m)) => (Some(m.to_string()), "launch"),
            (None, None, None) => (None, "unknown"),
        };
        let blocked = pm::blocked_reason(
            verified.as_ref().map(|v| v.mode.as_str()),
            &rm.argv,
            rm.live_signal,
        );
        Ok(json!({
            "supported": true,
            "modelSwitch": true,
            "mode": mode,
            "source": source,
            "switchable": blocked.is_none(),
            "blocked": blocked.map(Blocked::code),
            "modes": pm::TARGETS,
            // 起動の引数で指定した effort（指定がなければ null＝CLI の既定。DEC-20261223-hide-unknown-input-values）
            "effort": launched_effort(&rm.argv),
        }))
    }

    /// Shift+Tab を1回押したあと、モードが `from` から変わるのを待つ。変わったら新しい値。
    /// CLIの知らせは、変化の前が `from` のもの（この1回による変化）を待つ。押す前の変化が遅れて届いただけなら、次の知らせを待つ
    /// （上限まで来たら、そのときの最新の値を返す）。
    fn wait_mode_change(&self, run_id: &str, from: &str) -> Option<String> {
        let t0 = Instant::now();
        let mut seen: Option<String> = None;
        loop {
            std::thread::sleep(POLL);
            if let Some(v) = self.verified_mode(run_id)
                && v.mode != from
            {
                if v.source != "live" || v.from.as_deref().is_none_or(|f| f == from) {
                    return Some(v.mode);
                }
                seen = Some(v.mode);
            }
            if t0.elapsed() >= SETTLE_MAX {
                return seen;
            }
        }
    }

    /// 権限モードを切り替える。Shift+Tab を1回ずつ送り、着地（CLIの知らせ・会話ログ）を確かめながら目的のモードまで進める
    pub fn session_mode_set(&self, run_id: &str, target: &str) -> Result<Value> {
        let Some(target) = pm::normalize(target).filter(|t| pm::TARGETS.contains(t)) else {
            return Err(AppError::validation(tr!(
                "切り替えられるモードは default・acceptEdits・plan・auto です",
                "Only default, acceptEdits, plan, and auto can be switched to"
            )));
        };
        let rm = self.run_mode(run_id)?;
        if rm.adapter != Adapter::ClaudeCode {
            return Err(AppError::unsupported(tr!(
                "権限モードの切り替えは Claude Code だけです",
                "Permission modes can only be switched for Claude Code"
            )));
        }
        self.ensure_not_waiting_for_answer(run_id)?;
        let verified = self.verified_mode(run_id).map(|v| v.mode);
        if let Some(b) = pm::blocked_reason(verified.as_deref(), &rm.argv, rm.live_signal) {
            return Err(AppError::conflict(match b {
                Blocked::Unknown => tr!(
                    "現在のモードを会話ログで確認できません。メッセージを1回送ってから切り替えてください",
                    "The current mode can't be confirmed from the conversation log. Send a message first, then switch"
                ),
                Blocked::LaunchedLoose => tr!(
                    "権限の確認を省く設定で起動したセッションでは、切り替えの途中で意図しないモードに着く恐れがあるため、端末で切り替えてください",
                    "In a session launched with permission checks skipped, switching could pass through an unintended mode. Switch in the terminal"
                ),
                Blocked::OutOfCycle => tr!(
                    "現在のモード（bypassPermissions など）からは、ここでは切り替えられません。端末で切り替えてください",
                    "From the current mode (e.g. bypassPermissions) switching isn't supported here. Switch in the terminal"
                ),
                Blocked::NoSignal => tr!(
                    "このセッションではモードの変化を受け取れないため、切り替えを確かめられません。端末で切り替えてください（トークン計測がオフのとき・更新前に起動したセッション）",
                    "This session can't report mode changes, so a switch can't be confirmed. Switch in the terminal (token measurement is off, or the session started before the update)"
                ),
            }));
        }
        let mut current = verified.unwrap_or_default();
        for _ in 0..pm::MAX_PRESSES {
            if current == target {
                break;
            }
            self.session_input(run_id, SHIFT_TAB)?;
            match self.wait_mode_change(run_id, &current) {
                Some(next) => current = next,
                None => {
                    self.emit("sessionMode", Some(run_id));
                    return Err(AppError::conflict(trf!(
                        "切り替えを確認できませんでした（現在は {current} のままです）。端末で確認してください",
                        "Couldn't confirm the switch (still {current}). Check in the terminal"
                    )));
                }
            }
        }
        self.emit("sessionMode", Some(run_id));
        if current != target {
            return Err(AppError::conflict(trf!(
                "{target} に切り替えられませんでした（このセッションでは使えないモードかもしれません。現在は {current}）",
                "Couldn't switch to {target} (it may not be available in this session; now {current})"
            )));
        }
        Ok(json!({ "mode": current }))
    }
}
