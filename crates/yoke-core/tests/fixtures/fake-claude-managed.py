#!/usr/bin/python3
# -*- coding: utf-8 -*-
# 管理実行（DEC-20261226-task-orchestration）の試験用の架空 CLI。親と担当を、モデルなしで yoke-cli だけで演じる。
# 対応イベント（yokeは実行ファイル中の文字列で対応を確認する）:
# "SessionStart" "UserPromptSubmit" "PreToolUse" "PermissionRequest" "PostToolUse" "Notification" "Stop" "SessionEnd"
# 作業場所の .fixture/ に、受け取った指示と行ったことを run ごとに残す。.fixture/plan.json があれば親はそれを計画として出す。
import json, os, re, subprocess, sys, termios, tty

args = sys.argv[1:]
if args[:1] == ["--version"]:
    print("9.9.9 (Claude Code fixture)")
    sys.exit(0)
if args[:1] == ["--help"]:
    print("""Usage: claude [options] [command] [prompt]
  --settings <file-or-json>   Additional settings
  -r, --resume [value]        Resume
  --model <model>             Model
  --permission-mode <mode>    Permission mode to use for the session
  --append-system-prompt <p>  Append
  --allowedTools, --allowed-tools <tools...>  Tools to allow
  --plugin-dir <path>         Load a plugin from a directory""")
    sys.exit(0)

opt, prompt = {}, ""
i = 0
while i < len(args):
    if args[i] == "--":
        prompt = args[i + 1]
        break
    if args[i].startswith("--") and i + 1 < len(args):
        opt[args[i]] = args[i + 1]
        i += 2
    else:
        i += 1

os.makedirs(".fixture", exist_ok=True)
hook = ""
if "--settings" in opt:
    m = re.search(r'"command": "(.*) hook"', open(opt["--settings"], encoding="utf-8").read())
    hook = m.group(1).replace('\\"', '"') if m else ""
SID = "fx-" + str(os.getpid()) if "--resume" not in opt else opt["--resume"]


def emit(name, **kw):
    if hook:
        body = json.dumps(dict(hook_event_name=name, session_id=SID, cwd=os.getcwd(), **kw))
        subprocess.run(["sh", "-c", hook + " hook"], input=body.encode(), stdout=subprocess.DEVNULL)


def cli(*a):
    r = subprocess.run(["yoke-cli", "--json", "execution", *map(str, a)], capture_output=True)
    v = json.loads(r.stdout.decode())
    note({"cli": a[0], "ok": v["ok"], "data": v.get("data") if a[0] != "get" else None, "error": v.get("error")})
    return v.get("data") or {}


LOG = None


def note(v):
    if LOG:
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(json.dumps(v, ensure_ascii=False) + "\n")


GOOD = "| 項目 | 価格 | 出典 |\n|---|---|---|\n| A | 1 | 資料1 |\n"
BAD = "| 項目 | 価格 |\n|---|---|\n| A | 1 |\n"


def worker(v):
    step, att, n = v["step"]["id"], v["attempt"]["id"], v["attempt"]["number"]
    if os.path.exists(".fixture/crash-" + step):
        os.remove(".fixture/crash-" + step)
        sys.exit(1)
    # 表を出す工程だけ、プラグインの手順で指定された資料を取得する。
    if step == "S1" and "--plugin-dir" in opt:
        skill = os.path.join(opt["--plugin-dir"], "skills", "table-writing", "SKILL.md")
        if os.path.isfile(skill):
            with open(skill, encoding="utf-8") as f:
                for ref in re.findall(r"yoke-ref:([a-zA-Z0-9_-]+)", f.read()):
                    cli("read", "--asset", ref)
    review = [g for g in v["gates"] if g["kind"] == "review" and g["stepId"] == step]
    if review:
        src = v["inputs"][0]
        text = cli("read", "--artifact", src["artifactId"], "--version", src["version"])["content"]
        ok = "出典" in text and src["version"] >= 3
        body = {"summary": "確かめた", "reviews": [{"gateId": g["id"], "artifactId": src["artifactId"], "version": src["version"],
                "verdict": "pass" if ok else "fail", "reason": "1行目の出典を見た"} for g in review]}
    else:
        body = {"summary": "表を作った", "artifact": {"content": BAD if n == 1 else GOOD}}
    # 依頼者が決める工程は、問いをそろえて出す（.fixture/ask.json があればその中身）
    if any(g["kind"] == "approval" and g["stepId"] == step for g in v["gates"]):
        f = ".fixture/ask.json"
        body["ask"] = json.load(open(f, encoding="utf-8")) if os.path.exists(f) else {"title": "この表でよいですか", "recommend": "このまま進める"}
    result = cli("submit", "--revision", v["revision"], "--plan", v["planVersion"], "--step", step, "--attempt", att, "--body", json.dumps(body, ensure_ascii=False))
    if result.get("continueWith"):
        nxt = cli("get")
        assert nxt["step"]["id"] == result["continueWith"]
        assert nxt["attempt"]["id"] != att
        assert any(a["artifactId"] == step and a["passed"] for a in nxt["inputs"])
        worker(nxt)


def parent():
    for _ in range(60):
        v = cli("get")
        acts = {a["action"]: a for a in v.get("nextActions", [])}
        rev, plan = v["revision"], v.get("planVersion")
        if v["state"] == "completed":
            print("REPORT[" + ",".join(a["artifactId"] + str(a["version"]) for a in v["report"]["artifacts"]) + "]", flush=True)
            note({"report": v["report"]["claim"]})
            return
        if v["state"] in ("cancelled", "failed", "paused"):
            note({"stopped": v["state"]})
            return
        if v["state"] in ("awaiting_input", "final_review"):
            return  # 応答を終えて、人の判断を待つ
        if "propose" in acts:
            p = json.load(open(".fixture/plan.json", encoding="utf-8"))
            cli("propose", "--revision", rev, "--body", json.dumps(p, ensure_ascii=False))
        elif "delegate" in acts:
            if os.path.exists(".fixture/stall"):
                return  # 頼めるのに、頼まずに応答を終える
            extra = []
            if os.path.exists(".fixture/group"):
                for step in acts["delegate"].get("canContinueWith", []):
                    extra.extend(["--then", step])
            args = ("delegate", "--revision", rev, "--plan", plan, "--step", acts["delegate"]["stepId"], *extra)
            r = cli(*args)
            if extra and r.get("accepted"):
                assert cli(*args).get("attemptId") == r["attemptId"]
            if not r.get("accepted"):
                return
        elif "request_completion" in acts:
            r = cli("complete", "--revision", rev, "--plan", plan, "--summary", "比較表を作った", "--limitation", "資料は1件")
            if r.get("state") == "final_review":
                return
        else:
            if any(w["kind"] == "gate" for w in v["waiting"]):
                return
            cli("wait", "--after", v["lastSeq"], "--timeout", 20)


def turn(text):
    emit("UserPromptSubmit", prompt_id="p", prompt="x")
    note({"prompt": text})
    v = cli("get")
    if v.get("role") == "worker":
        worker(v)
    elif v:
        parent()
    emit("Stop", prompt_id="p")
    print("RESPONSE_DONE", flush=True)


emit("SessionStart", source="startup")
LOG = ".fixture/" + str(os.getpid()) + ".jsonl"
note({"system": opt.get("--append-system-prompt", ""), "allowed": opt.get("--allowedTools"), "resume": opt.get("--resume"),
      "skills": sorted(os.listdir(opt["--plugin-dir"] + "/skills")) if "--plugin-dir" in opt else []})
print("READY", flush=True)
if sys.stdin.isatty():
    tty.setcbreak(sys.stdin.fileno(), termios.TCSANOW)
if prompt:
    turn(prompt)
buf = b""
while True:
    c = os.read(sys.stdin.fileno(), 1024)
    if not c:
        break
    buf += c
    while b"\r" in buf or b"\n" in buf:
        line, buf = re.split(rb"[\r\n]", buf, maxsplit=1)
        text = line.replace(b"\x1b[200~", b"").replace(b"\x1b[201~", b"").decode("utf-8", "replace").strip()
        if text:
            turn(text)
