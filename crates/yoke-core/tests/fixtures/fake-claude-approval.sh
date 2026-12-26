#!/bin/sh
# yokeのテスト用fixture CLI：PermissionRequestのフックを実行しながら、端末の入力も待つ（DEC-20261130-chat-approvals-questions）。
# 実機（Claude Code 2.1.332）と同じく、フックの応答と端末の入力のどちらか先の方で進む。
# "SessionStart" "UserPromptSubmit" "PreToolUse" "PermissionRequest" "PostToolUse" "Notification" "Stop" "SessionEnd"
case "$1" in
  --version) echo "9.9.9 (Claude Code fixture)"; exit 0 ;;
  --help) echo "  --settings <file-or-json>   Additional settings"; exit 0 ;;
esac
while [ $# -gt 0 ]; do
  case "$1" in
    --settings) SETTINGS="$2"; shift 2 ;;
    *) shift ;;
  esac
done
HOOK=$(sed -n 's/.*"command": "\(.*\) hook".*/\1/p' "$SETTINGS" | head -1)
MODE=$(sed -n 's/.*"command": ".* \(permission\)".*/\1/p' "$SETTINGS" | head -1)
echo "MODE[$MODE]"
emit() { printf '%s' "$1" | sh -c "$HOOK hook"; }
C='"session_id":"fx-ap","prompt_id":"p1"'
emit "{\"hook_event_name\":\"SessionStart\",$C,\"source\":\"startup\"}"
emit "{\"hook_event_name\":\"UserPromptSubmit\",$C,\"prompt\":\"x\"}"
n=0
# 1行読むごとに：ask=質問、plan=計画の承認、planned=計画の承認のあとのhook（モードは acceptEdits）、
# kill=フックを終了（Escの代わり）、done=端末で答えて実行が終わった、それ以外=Bashの承認要求
while read -r cmd; do
  case "$cmd" in
    kill) kill "$(cat "$SETTINGS.pid")" ;;
    done) emit "{\"hook_event_name\":\"PostToolUse\",$C,\"tool_name\":\"Bash\",\"tool_use_id\":\"t$n\"}" ;;
    planned) emit "{\"hook_event_name\":\"PostToolUse\",$C,\"permission_mode\":\"acceptEdits\",\"tool_name\":\"ExitPlanMode\",\"tool_use_id\":\"t$n\"}" ;;
    ask|run|plan)
      n=$((n + 1))
      if [ "$cmd" = ask ]; then
        T='"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which?","header":"H","multiSelect":false,"options":[{"label":"Red","description":"r"},{"label":"Blue","description":"b"}]}]}'
      elif [ "$cmd" = plan ]; then
        T='"tool_name":"ExitPlanMode","tool_input":{"plan":"# Plan\n\n1. Edit src/a.ts","planFilePath":"/tmp/fx-plan.md"}'
      else
        T="\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"npm test $n\"}"
      fi
      emit "{\"hook_event_name\":\"PreToolUse\",$C,$T,\"tool_use_id\":\"t$n\"}"
      printf '%s' "{\"hook_event_name\":\"PermissionRequest\",$C,$T}" > "$SETTINGS.req"
      ( OUT=$(sh -c "echo \$\$ > '$SETTINGS.pid'; exec $HOOK permission" < "$SETTINGS.req"); echo "DECISION$n[$OUT]" ) & ;;
    *) echo "got:$cmd" ;;
  esac
done
