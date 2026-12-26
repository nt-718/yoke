//! runごとに画面・自動化が使える機能（DEC-20261212-feature-based-ui）。純粋関数。
//!
//! 画面や自動化が CLI の名前（`adapter`）で機能を分けないよう、CLI ごとの差分をここに閉じ込める。
//! 起動時に記録した能力（`runs.capability_snapshot_json`）があればそれを使い、
//! 記録にない古い run だけ CLI ごとの既定に戻る。
use super::types::Adapter;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFeatures {
    /// 会話を「再開」できる（能力 resume が false でなく、会話の ID を取れている）
    pub resume: bool,
    /// 画像のほかにファイル（CSV・テキスト・PDF など）を添付できる（DEC-20261205-chat-file-attachments）
    pub file_attachments: bool,
    /// 入力欄の @ でサブエージェントを候補に出せる（DEC-20261205-mention-subagents）
    pub subagent_mentions: bool,
    /// 応答の終わりを観測でき、自動化・yoke-cli から依頼を送れる（能力 activityEvents が false でない。DEC-20261127-automations）
    pub send_prompt: bool,
}

/// 記録した能力の値（"true"・"false"・"unknown"）。キーがなければ None
fn cap<'a>(caps: &'a Value, key: &str) -> Option<&'a str> {
    caps.get(key)?.get("value")?.as_str()
}

/// 能力が false でないか。記録にないときは CLI ごとの既定
fn not_false(caps: &Value, key: &str, default: bool) -> bool {
    match cap(caps, key) {
        Some(v) => v != "false",
        None => default,
    }
}

pub fn run_features(adapter: Adapter, caps: &Value, has_native_session: bool) -> RunFeatures {
    // CLI ごとの既定（能力の記録にないもの・ヘルプから分からないもの）
    let claude = adapter == Adapter::ClaudeCode;
    RunFeatures {
        resume: has_native_session && not_false(caps, "resume", claude),
        file_attachments: claude,
        subagent_mentions: claude,
        send_prompt: not_false(caps, "activityEvents", claude),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn caps(resume: &str, activity: &str) -> Value {
        json!({ "resume": { "value": resume }, "activityEvents": { "value": activity } })
    }

    #[test]
    fn follows_recorded_capabilities() {
        // Claude Code：--resume があり、hooks は実受信待ち（unknown）
        let f = run_features(Adapter::ClaudeCode, &caps("true", "unknown"), true);
        assert!(f.resume && f.send_prompt && f.file_attachments && f.subagent_mentions);
        // 会話の ID がなければ再開できない
        assert!(!run_features(Adapter::ClaudeCode, &caps("true", "unknown"), false).resume);
        // ヘルプに --resume・--settings がない Claude Code は、名前が同じでも再開・送信できない
        let old = run_features(Adapter::ClaudeCode, &caps("false", "false"), true);
        assert!(!old.resume && !old.send_prompt);
        // Codex：再開・応答の終わりの観測に対応しない
        let codex = run_features(Adapter::Codex, &caps("false", "false"), true);
        assert!(
            !codex.resume
                && !codex.send_prompt
                && !codex.file_attachments
                && !codex.subagent_mentions
        );
    }

    #[test]
    fn missing_record_falls_back_to_cli_default() {
        let empty = json!({});
        let claude = run_features(Adapter::ClaudeCode, &empty, true);
        assert!(claude.resume && claude.send_prompt);
        let codex = run_features(Adapter::Codex, &empty, true);
        assert!(!codex.resume && !codex.send_prompt);
        assert!(!run_features(Adapter::ClaudeCode, &Value::Null, false).resume);
    }
}
