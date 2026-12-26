//! 表示言語（DEC-20261130-english-support）。言語はプロセスで1つのため、ほかのテストと別のプロセスになる結合テストに置く。

use serde_json::json;
use std::sync::Arc;
use yoke_core::app::{Core, InitOptions, Mode, NullSink};
use yoke_i18n::{Lang, lang};

fn open(root: &std::path::Path) -> Arc<Core> {
    Core::init(
        InitOptions {
            mode: Mode::Real,
            root: root.to_path_buf(),
            bridge_path: None,
            app_version: "test".into(),
            start_ingest: false,
            start_control: false,
        },
        Arc::new(NullSink),
    )
    .unwrap()
}

#[test]
fn language_setting_is_validated_applied_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let core = open(dir.path());
    // 既定はシステムに合わせる（本体がOSの言語を渡さなければ日本語）
    assert_eq!(core.settings().unwrap()["language"], "system");
    assert_eq!(lang(), Lang::Ja);

    core.update_settings(&json!({ "language": "en" })).unwrap();
    assert_eq!(lang(), Lang::En);
    // yoke-cli が読むファイル
    let file = || std::fs::read_to_string(dir.path().join(yoke_i18n::LANG_FILE)).unwrap();
    assert_eq!(file(), "en");
    let e = core
        .update_settings(&json!({ "language": "fr" }))
        .unwrap_err();
    assert_eq!(e.message, "language must be one of: system, ja, en");
    assert_eq!(core.settings().unwrap()["language"], "en");

    // 開き直しても英語
    drop(core);
    yoke_i18n::set_lang(Lang::Ja);
    let core = open(dir.path());
    assert_eq!(lang(), Lang::En);

    // システムに合わせる：OSの言語に従う
    core.update_settings(&json!({ "language": "system" }))
        .unwrap();
    assert_eq!(lang(), Lang::Ja);
    yoke_i18n::set_system(Lang::En);
    core.update_settings(&json!({ "language": "system" }))
        .unwrap();
    assert_eq!(lang(), Lang::En);
    core.update_settings(&json!({ "language": "ja" })).unwrap();
    assert_eq!(lang(), Lang::Ja);

    // 英語：エラー・エージェントの検証・スラッシュコマンドの説明
    core.update_settings(&json!({ "language": "en" })).unwrap();
    let e = core.task_get("nope").unwrap_err();
    assert_eq!(e.message, "Task not found");
    let e = core
        .update_settings(&json!({ "timezone": "x" }))
        .unwrap_err();
    assert_eq!(e.message, "Invalid time zone name (e.g. Asia/Tokyo)");
}
