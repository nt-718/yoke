#!/bin/sh
# 自動化（DEC-20261127-automations）のテスト用fixture CLI。応答終了（Stop）のたびに端末から1行読み、受け取った内容を表示して次の応答を返す。
# 実CLIのpayloadを採取したものではない（形は fake-claude.sh と同じ）。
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
    exit 0 ;;
esac
SETTINGS=""
PROMPT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --settings) SETTINGS="$2"; shift 2 ;;
    --) PROMPT="$2"; break ;;
    *) shift ;;
  esac
done
[ -n "$PROMPT" ] && printf 'INITIAL_PROMPT[%s]\n' "$PROMPT"
HOOK=$(sed -n 's/.*"command": "\(.*\) hook".*/\1/p' "$SETTINGS" | head -1)
emit() { printf '%s' "$1" | sh -c "$HOOK hook"; }
# セッションIDはテストごとに変えられる（会話ログを書くテストが、ほかのテストと同じログを読まないように）
SID=$(cat "$PWD/.git/fx-sid" 2>/dev/null || echo fx-loop-1)
emit "{\"hook_event_name\":\"SessionStart\",\"session_id\":\"$SID\",\"source\":\"startup\",\"cwd\":\"$PWD\"}"
n=1
while :; do
  emit "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"$SID\",\"prompt_id\":\"p$n\",\"prompt\":\"x\"}"
  emit "{\"hook_event_name\":\"Stop\",\"session_id\":\"$SID\",\"prompt_id\":\"p$n\"}"
  echo "TURN_DONE[$n]"
  IFS= read -r line || exit 0
  printf 'GOT[%s]\n' "$line" | tr -d '\033'
  case "$line" in *exit*) exit 0 ;; esac
  n=$((n+1))
done
