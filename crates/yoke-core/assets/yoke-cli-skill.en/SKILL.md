---
name: yoke-cli
description: Operate yoke (an app for managing AI agents) with the yoke-cli command. Use when checking issues, proposing new work or task launches, registering agent definitions, sending requests to sessions and waiting for responses, or reading the end of a conversation.
---

# Using yoke-cli

Available only while yoke is running (requests go to the control socket yoke opens). From an AI, always add `--json` and read the result as JSON.

## Output and exit codes

- Result of `--json`: success is `{"ok":true,"data":…}`, failure is `{"ok":false,"error":{"code","message","retryable"}}`.
- Exit codes: 0 success / 1 validation or other failure / 2 conflict (revision mismatch, wait timeout, can't send now) / 3 can't connect to yoke / 4 target not found / 5 denied (permission level, denied on screen, limit).
- On 3, tell the person to start yoke. Don't try to start it yourself.

## Commands

| Command | What it does |
|---|---|
| `yoke-cli status --json` | Version, mode, number of running sessions, and caller |
| `yoke-cli agent list [--archived]` / `agent get <name or ID>` | Agents (with launch statistics) |
| `yoke-cli agent import <file.md> [--new]` / `agent export <name or ID> [-o file]` / `agent archive <name or ID>` / `agent restore <name or ID>` | Import and export agent files (below), archive and restore |
| `yoke-cli project list` / `project get <id>` | Projects |
| `yoke-cli project places <id>` | Configured places (base folder, repositories, CLI instruction and settings files) |
| `yoke-cli project inspect <folder>` / `project add <folder> [--name <name>] [--repo <name>…]` | Inspect a folder (doesn't add it: whether it is Git, repositories inside, projects already added) and add it as a project (no files change; folders without Git are fine). An already added folder is 2. The home folder itself, hidden folders, Library, and system folders are 1 (a person adds them on screen) |
| `yoke-cli project update <id> [--name …] [--agent <name or ID>]` / `project add-repo <id> <folder> [--repo <name>…]` | Project name, default agent, and adding repositories |
| `yoke-cli shell open <target> [--in auto\|tab\|row\|col]` / `shell list` | Open a shell pane (opening only; commands can't be typed or ended) and list open ones |
| `yoke-cli editor open <target> [path] [--line N]` | Open in an editor (nvim/vim) pane |
| `yoke-cli app list` / `app open <target> [path] [--app <ID> \| --kind editor\|terminal\|finder]` | Open in an external app (Cursor, a terminal, Finder, etc.) |
| `yoke-cli git status\|log\|branches <target> [--repo <name>]` / `git changes <target>` / `git diff <target> <path> [--repo …]` | Git status, history, changes, and diffs (read only). With several repositories, `--repo` is required (not for changes) |
| `yoke-cli unit list --project <id>` / `unit get <id>` / `worktree list --project <id>` | Working folders and worktrees (read only; create with propose work) |
| `yoke-cli main-test status\|start\|end <target> [--repo <name>]` (end takes `--forget`) | Test in main. Brings the working folder's current state (including uncommitted and untracked changes) into the main clone, for tests that only run there such as docker, then puts the main clone back on its branch. Fix things in the working folder, not in the main clone. start and end ask a person to confirm |
| `yoke-cli task list [--project <id>] [--archived]` / `task get <id>` | Tasks |
| `yoke-cli task create --project <id> --title <title> [--objective <request>]` | Create a task |
| `yoke-cli task update <id> --expected-revision <revision> [--title …] [--objective …] [--effort low\|medium\|high\|xhigh\|max]` / `task archive <id>` | Update a task (2 if the revision differs) |
| `yoke-cli knowledge list` / `knowledge get <id>` / `knowledge import <file.md> [--title …] [--project <id>]` | Memories and rules |
| `yoke-cli tool list [--query …] [--kind script\|openapi\|other]` / `tool get <name or ID>` | List tools (scripts and OpenAPI definitions AI uses) and details (OpenAPI definitions include their endpoints) |
| `yoke-cli playbook list [--query …]` / `playbook get <name or ID>` | List playbooks (how a piece of work proceeds: steps and done-when conditions) and details. Read only (create and edit them in the app) |
| `yoke-cli tool register <file> [--name …] [--purpose <when to use it>] [--usage <how to call it>]` / `tool update <t> [--name …] [--purpose …] [--usage …] [--file <file>]` / `tool archive <t>` / `tool restore <t>` | Register and change tools. Files are referenced only (never copied or run). Don't write secrets; use environment variable names |
| `yoke-cli skill list [--query …] [--kind managed\|native\|vendor] [--archived]` / `skill get <name or ID>` | List skills and details (deployment targets, availability in CLIs, structure check). Kinds: managed = created in yoke, native = existing folder (the original is referenced as is), vendor = managed externally (can't be edited) |
| `yoke-cli skill source candidates` / `skill source add <folder>` / `skill source list` / `skill source remove <id>` | Register skill folders (no files change) and unregister them |
| `yoke-cli skill create --name <name> --description <description> [--body …\|--body-file f]` / `skill duplicate <s>` / `skill check <s>` / `skill scan` / `skill install-bundled` | Create, duplicate, check, and rescan skills managed by yoke |
| `yoke-cli skill deploy-plan <s> --cli claude_code\|codex --to personal\|project [--project <id>]` → `skill deploy --plan <planId>` | Deploy to the CLI's skills folder (preview first; `--yes` does both). Undeploy with `skill undeploy <deployment ID>` |
| `yoke-cli skill archive <s>` / `skill restore <s>` | Remove from the list and agents, or restore (files are kept; undeploy first if deployed) |
| `yoke-cli skill toggle-plan <s> --cli … --enable\|--disable` → `skill toggle --plan <planId>` | Enable or disable in the CLI's settings (after viewing the diff) |
| `yoke-cli skill file get <s> [path]` / `skill file put <s> <path> --from <file> --expected-hash <hash>` | Show and save skill files (2 if the hash differs) |
| `yoke-cli settings default-model [--cli claude_code\|codex] [<model>]` | Default model (used at launch when the agent has none; "" for the CLI default) |
| `yoke-cli session list [--live] [--agent <name or ID>] [--task <id>]` / `session get <sessionId>` | Sessions |
| `yoke-cli session plan --task <id> [--agent <name or ID>] [--workspace project] [--prompt] [--effort …]` | Preview a launch (doesn't launch). Returns `planId` |
| `yoke-cli session launch --plan <planId>` | Launch from a previewed plan |
| `yoke-cli session send <runId> <request> [--wait] [--timeout seconds]` | Send a request to a Claude Code session whose response has finished. `--wait` waits for the next finished response |
| `yoke-cli session wait <runId> --until response_finished\|exited [--timeout seconds]` | Wait for a state (returns at once if already in it) |
| `yoke-cli session tail <runId> [--limit N]` | Latest messages in the conversation log |
| `yoke-cli bookmark list --task <id>\|--run <runId>` / `bookmark add --run <runId> --item <message ID>` / `bookmark remove <id>` | Chat bookmarks (the message ID is `id` in `session tail --json`) |
| `yoke-cli session stop <runId> [--mode interrupt\|graceful\|force]` / `session resume <sessionId>` / `session rename <sessionId> <name>` | Stop, resume, rename |
| `yoke-cli context check --project <id> [--agent <name>]` / `context fix <ID> --project <id> [--yes]` | Size of the instruction files the CLI reads (CLAUDE.md, rules) and what to review. Fixes only with --yes (remove duplicates and missing imports, move big sections to “only when needed” library knowledge) |
| `yoke-cli session context <runId>` / `context recent` | Context review (at start, peak, compactions, instruction files read, largest tool outputs) / recent heavy conversations |
| `yoke-cli agent usage <name>` | How often an agent's skills and “only when needed” knowledge were invoked in recent launches (find unused ones) |
| `yoke-cli session interrupted` → `session resume --interrupted` | List and resume all sessions interrupted when yoke quit or crashed |
| `yoke-cli session continue <runId> [--message <text>\|-] [--keep] [--yes]` | Break a long conversation: launch in the same working folder and agent with a handoff note as the first message (without --yes, only the note and the plan; stops the original by default) |
| `yoke-cli attention list` | List sessions waiting for approval or input, and decisions needed in handed-off work (`kind` is `managed`; the question and recommendation are in `ask`) |
| `yoke-cli usage summary [--from YYYY-MM-DD] [--to YYYY-MM-DD]` | Usage (measured tokens, estimated cost, and usage limits are separate values) |
| `yoke-cli workspace open <runId>` / `workspace arrange tab\|auto\|row\|col` | Change what the screen shows |
| `yoke-cli screen show` | The current screen (what is shown, tab and pane IDs, open dialog) |
| `yoke-cli screen open <screen> [target] [--tab …] [--in auto\|tab\|row\|col]` | Open a screen: dashboard, workspace, projects, project, task, session, usage, rules, memory, skills, tools, agents, automations, settings. project, task, and session need a target ID (a runId for session) |
| `yoke-cli screen file <target> <path>` / `screen changes <target> [--in …]` | Show a file (read only) or review changes. target is `run:<ID>`, `project:<ID>`, `unit:<ID>`, or `worktree:<ID>` |
| `yoke-cli screen issue --project <id> <key>` | Open an issue under the project's Issues |
| `yoke-cli screen new-work --project <id> [--title …] [--objective …\|--objective-file f] [--branch …] [--base …] [--repo …] [--issue …]` | Open New work with values filled in (a person presses create) |
| `yoke-cli screen launch --task <id> [--agent <name or ID>] [--workspace …]` | Open the launch dialog (a person presses start) |
| `yoke-cli screen focus\|close <paneId>` / `screen zoom <paneId> [--off]` | Move to, close, or maximize a pane. Closing doesn't stop the session. Shell, editor, and unsaved panes can't be closed |
| `yoke-cli issue sources --project <id>` | Where the project's issues come from (GitHub repositories, Backlog projects) |
| `yoke-cli issue list --project <id> [--source github\|backlog] [--pr] [--state open\|closed\|all] [--mine] [--query …]` / `issue get --project <id> <key>` | List and get issues and PRs (read only) |
| `yoke-cli propose work --project <id> --title <title> --branch <branch> [--repo <name>…] [--base <start point>] [--objective <request>] [--agent <name or ID>] [--issue <key>…] [--no-launch] [--reason <reason>] [--wait]` | Propose new work (working folder, task, launch). A person applies it on screen |
| `yoke-cli propose work --at <target> --title <title> [--objective <request>] [--agent <name or ID>] [--no-changes] [--no-launch] [--reason <reason>] [--wait]` | Propose another task in an existing place (reviewing a diff, investigating). No working folder is created. target is `run:<ID>` (that session's working folder), `unit:<ID>`, `worktree:<ID>`, `project:<ID>`, or `repo:<projectID>/<name>`. When launched, the conversation and diff are shown side by side |
| `yoke-cli propose launch --task <id> [--agent <name or ID>] [--workspace …] [--prompt] [--reason <reason>] [--wait]` | Propose launching an existing task |
| `yoke-cli propose memory --project <id> --title <title> --body …\|--body-file f [--run <runId>] [--reason <reason>] [--wait]` | Propose something worth remembering from the work (up to 4000 characters). A person edits it, chooses which agents get it, and saves it. Sessions can't save memories directly with `knowledge import` |
| `yoke-cli proposal list [--status pending\|…] [--mine]` / `proposal get <id>` / `proposal wait <id> [--timeout seconds]` | Status of proposals (pending, applied, rejected, handed_off = edited on screen, failed, expired) |
| `yoke-cli execution …` | Only for lead and worker sessions of handed-off work, which get instructions at launch. People approve, pause, and resume on the yoke screen |

## Agent file format

```markdown
---
name: Reviewer
icon: 🔍
summary: Reviews diffs against the conventions
cli: claude_code
model:
knowledge: []
skills: []
yoke-tools: []         # Tool names or IDs (separate from tools in Claude Code subagents)
args: []
context: project       # project = also the repository's CLAUDE.md and skills (default for new agents) / selected = only the chosen knowledge and skills / all = as the CLI does
autocompact: 200000    # auto-compact size in tokens (0 = the CLI default; omit for the Settings default)
---
(the role instructions go from here)
```

An agent with the same name is updated (its revision increases by one). Use `--new` to avoid overwriting (2 if the name exists).

## Proposals (creating and launching a task)

- For new work, submit a proposal with `propose work` instead of `task create` → `session plan` → `session launch`. It appears on the yoke screen (the assistant panel). When a person reviews it (branch, working folder, request, agent, warnings) and presses Apply, the working folder, task, and session are created the same way as New work (⌘N).
- To launch an existing task, use `propose launch`.
- A person can change the title, request, agent, and whether to launch on the card before applying. What they changed is in `data.payload.editedByHuman`, and the result is in `data.payload`.
- A proposal creates nothing until it is applied. After submitting, wait with `--wait` (or `proposal wait <id>`), read `data.status` and `data.result` (`taskId`, `unitId`, `runId`, `launched`, `launchBlockers`), and report to the person.
- If `rejected`, read `data.message` (the reason) and don't submit the same proposal again. `handed_off` means a person edits it on screen (the result isn't recorded in the proposal).
- If `launchBlockers` is not empty, the working folder and task were created, but a person checks the launch in the launch dialog.
- Up to 10 pending proposals per session. They expire after 24 hours.
- Use branch names with letters or digits (the working folder is named after the branch, e.g. `fix/login-timeout`). The request becomes the first message to the launched agent as is.

## Rules

- **Never approve on someone's behalf.** You can't send to sessions waiting for approval or input (`session send` fails with 2). A person approves in the CLI's own screen. Only look at the situation with `attention list`.
- `session launch` / `session send` / `session resume` use the CLI's (Claude Code / Codex) usage limits. Run them only when needed.
- From inside a session started by yoke, `launch` / `send` / `stop` / `resume`, skill `deploy` / `toggle` / `undeploy` / `file put` / `archive` / `restore`, agent `import` / `archive`, `knowledge import --kind rule`, `tool register` / `update` / `archive` / `restore`, `project add` / `add-repo`, and `open` of `shell` / `editor` / `app` show a confirmation on the yoke screen and wait until a person allows it (denied after 5 minutes). If denied (5), don't repeat the operation. `project add` / `add-repo` ask every time. Changes to agents, rules, and tools also ask every time (showing the diff and arguments that loosen permissions). Unless asked, don't write arguments that loosen permissions (`--dangerously-skip-permissions`, `--permission-mode`, `--allowedTools`, etc.).
- Skills written under an agent's `skills:` are loaded for that session only at launch for Claude Code agents (`yoke-agent:<name>`; no deployment needed). Codex uses only deployed skills.
- Tools written under an agent's `yoke-tools:` are passed at launch as a name, purpose, usage, and file path (not the contents). Permission to run or read them still follows the CLI's prompts.
- Before deploying or enabling/disabling a skill, show the person the target and diff with `deploy-plan` / `toggle-plan`, then apply with `--plan`. A skill with the same name at the target (not deployed by yoke) isn't overwritten (2).
- To send a request and see the result: `session send <runId> "…" --wait --json` → `session tail <runId> --json`.
- Move the screen only when the user asks. If a person is using it or has a dialog open, you get 2 (conflict). Don't retry; tell the user (up to 20 times a minute).
- Raw terminal output isn't available. Read the conversation with `session tail`.
