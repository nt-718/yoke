#!/bin/sh
# yokeのテスト用fixture CLI。Claude Codeの公式経路（--settingsのhooks/status line）を模倣する。
# 実CLIのpayloadを採取したものではない（形はcode.claude.com/docs/en/hooks の記載に従う）。
# 対応イベント（yokeは実行ファイル中の文字列で対応を確認する）:
# "SessionStart" "UserPromptSubmit" "PreToolUse" "PermissionRequest" "PostToolUse" "Notification" "Stop" "SessionEnd"
case "$1" in
  --version) echo "9.9.9 (Claude Code fixture)"; exit 0 ;;
  --help)
    echo "Usage: claude [options] [command] [prompt]"
    echo "  --settings <file-or-json>   Additional settings"
    echo "  -r, --resume [value]        Resume"
    echo "  --model <model>             Model"
    echo "  --permission-mode <mode>    Permission mode to use for the session"
    echo "  --effort <level>            Effort level for the current session"
    echo "  --append-system-prompt <p>  Append"
    echo "  --plugin-dir <path>         Load a plugin from a directory"
    echo "  --setting-sources <sources> Comma-separated list of setting sources"
    echo "  --strict-mcp-config         Only use MCP servers from --mcp-config"
    echo "  --autocompact <auto|tokens> Auto-compact window size (auto, or at least 100k tokens)"
    exit 0 ;;
esac
SETTINGS=""
RESUME=""
PROMPT=""
SYSPROMPT=""
PLUGIN=""
SOURCES="(unset)"
STRICT=0
MODE=""
AUTOCOMPACT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --settings) SETTINGS="$2"; shift 2 ;;
    --resume) RESUME="$2"; shift 2 ;;
    --append-system-prompt) SYSPROMPT="$2"; shift 2 ;;
    --plugin-dir) PLUGIN="$2"; shift 2 ;;
    --setting-sources) SOURCES="$2"; shift 2 ;;
    --strict-mcp-config) STRICT=1; shift ;;
    --permission-mode) MODE="$2"; shift 2 ;;
    --effort) shift 2 ;;
    --autocompact) AUTOCOMPACT="$2"; shift 2 ;;
    --) PROMPT="$2"; break ;;
    *) shift ;;
  esac
done
echo "fixture claude started (resume=$RESUME)"
# 起動時の引数で受け取った最初のメッセージ（`--` の後の1要素）
[ -n "$PROMPT" ] && printf 'INITIAL_PROMPT[%s]\n' "$PROMPT"
# 自動で圧縮する量（DEC-20261205-auto-compact-threshold）
[ -n "$AUTOCOMPACT" ] && printf 'AUTOCOMPACT[%s]\n' "$AUTOCOMPACT"
# 起動時の権限モード（DEC-20261205-task-agent-model-mode）
[ -n "$MODE" ] && printf 'PERMISSION_MODE[%s]\n' "$MODE"
# 起動時に追加された指示（役割の指示・知識）
[ -n "$SYSPROMPT" ] && printf 'SYSTEM_PROMPT[%s]\n' "$SYSPROMPT"
# 読み込む文脈（DEC-20261128-agent-only-knowledge）
printf 'CONTEXT[sources=%s strict=%s automem=%s]\n' "$SOURCES" "$STRICT" "${CLAUDE_CODE_DISABLE_AUTO_MEMORY:-}"
# セッション単位のプラグイン（エージェントに紐づけたスキル。DEC-20261128-agent-skills-per-session）
[ -n "$PLUGIN" ] && printf 'PLUGIN_SKILLS[%s]\n' "$(ls "$PLUGIN/skills" | tr '\n' ' ')"
HOOK=$(sed -n 's/.*"command": "\(.*\) hook".*/\1/p' "$SETTINGS" | head -1)
SL=$(sed -n 's/.*"command": "\(.*\) statusline".*/\1/p' "$SETTINGS" | head -1)
emit() { printf '%s' "$1" | sh -c "$HOOK hook"; }
SID="fx-session-1"
emit "{\"hook_event_name\":\"SessionStart\",\"session_id\":\"$SID\",\"source\":\"startup\",\"cwd\":\"$PWD\"}"
# 実際に読み込まれた指示ファイル（DEC-20261205-context-estimate-and-measure）
[ -f "$PWD/CLAUDE.md" ] && emit "{\"hook_event_name\":\"InstructionsLoaded\",\"session_id\":\"$SID\",\"file_path\":\"$PWD/CLAUDE.md\",\"memory_type\":\"Project\",\"load_reason\":\"session_start\"}"
printf '{"session_id":"%s","model":{"id":"fixture-model","display_name":"Fixture"},"cost":{"total_cost_usd":0.05},"context_window":{"used_percentage":12.5,"context_window_size":200000,"current_usage":{"input_tokens":100,"output_tokens":7,"cache_creation_input_tokens":400,"cache_read_input_tokens":24500}},"rate_limits":{"five_hour":{"used_percentage":81,"resets_at":4102444800}}}' "$SID" | sh -c "$SL statusline"
emit "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\",\"prompt\":\"x\"}"
emit "{\"hook_event_name\":\"PreToolUse\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"npm test\"},\"tool_use_id\":\"t1\"}"
emit "{\"hook_event_name\":\"PermissionRequest\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"npm test\"}}"
echo "WAITING_FOR_APPROVAL"
read answer
echo "got:$answer"
emit "{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"npm test\"},\"tool_use_id\":\"t1\"}"
emit "{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\",\"tool_name\":\"Skill\",\"tool_input\":{\"skill\":\"project-review\"},\"tool_use_id\":\"t2\"}"
# 圧縮の後の SessionStart と、増えた量（DEC-20261205-context-estimate-and-measure）
emit "{\"hook_event_name\":\"SessionStart\",\"session_id\":\"$SID\",\"source\":\"compact\",\"cwd\":\"$PWD\"}"
# 圧縮の後に戻す依頼（DEC-20261205-reinject-first-request）：SessionStart（compact）のフックの出力
RC=$(sed -n 's/.*"command": "\(.* recall .*\)".*/\1/p' "$SETTINGS" | head -1)
[ -n "$RC" ] && printf 'RECALL[%s]\n' "$(echo '{}' | sh -c "$RC" | tr '\n' ' ')"
printf '{"session_id":"%s","context_window":{"used_percentage":30,"context_window_size":200000,"current_usage":{"input_tokens":60000,"output_tokens":7,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}' "$SID" | sh -c "$SL statusline"
emit "{\"hook_event_name\":\"Stop\",\"session_id\":\"$SID\",\"prompt_id\":\"p1\"}"
echo "RESPONSE_DONE"
read bye
exit 0
