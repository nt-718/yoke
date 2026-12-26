# Using yoke

[日本語](22-usage.md)

Choose a folder, write a request, and start a conversation with an agent. This guide takes you from your first task to arranging conversations and reviewing changes. yoke uses the Claude Code and Codex CLIs you have installed and signed in to.

## Requirements

- macOS 14 or later on Apple Silicon (developed and checked on macOS 15.4.1)
- Node.js 24 (`.node-version` = 24.4.1), Rust (`rust-toolchain.toml` = 1.100.0), Xcode Command Line Tools (git)
- The CLIs you want to use, installed and logged in: Claude Code (`claude`), Codex (`codex`)

## Getting started

```bash
npm ci
npm run dev      # builds yoke-bridge and yoke-cli, then starts tauri dev
```

Development uses `.dev-data/` inside this checkout, separate from the installed app's data. See [Contributing](../CONTRIBUTING.en.md) for the full setup, including Python dependencies for documentation checks.

![Your first task: choose a folder, send a request, then review changes](diagrams/first-task.svg)

### 1. Choose a working folder

On first launch, Home only offers **Choose folder**. Select a repository folder. No fictional usage or sessions appear in this initial state.

### 2. Write a request

Describe the target and the result you want, for example: “Find why the screen does not update after login and suggest a fix.” The task name, branch (`yoke/…`), and base branch are filled in for you; open the summary below the request to change them.

### 3. Start the conversation

Press **Start** to launch the agent and send your request as the first message. **Create** registers the task without launching it. Review any trust or authentication prompts shown by the CLI before continuing.

To look around with sample data, go to **Settings → Diagnostics → Mode**. Demo data is kept in a separate database.

⌘N, the project header, and the task list all open the same **New work** dialog. To register a task first, expand the summary below the request and set **Where to work** to **Choose when starting (create only the task)**, then press **Create**. This also works without a registered repository, and you can register a task using only its name.

To build the app for local use (not signed or notarized):

```bash
npm run build    # target/release/bundle/macos/yoke.app
```

## Language

yoke is available in English and Japanese. By default it follows macOS: Japanese if that is your first language, English otherwise. Change it any time under **Settings → General → Display → Language**, or from the command palette (type `language`). The app, native menus, notifications, and `yoke-cli` all follow this setting.

Text that yoke gives to AIs or writes to files (headings of role instructions and selected knowledge, TASK.md, rules, issue copies, the bundled agent template and skill) uses the language in effect when it is created. Existing files aren't rewritten, and records such as past activity stay in the language they were written in.

## Choose your next action on Home

![Home as of 2026-11-30: 1. Ready for review, 2. Needs attention, 3. Sessions](screenshots/01-dashboard.png)

1. **Ready for review**: open tasks whose response or session has ended and inspect the changes.
2. **Needs attention**: go to a conversation waiting for approval or input, read the request, and respond.
3. **Sessions**: see the CLIs, states, and observed usage of work running in parallel.

The sentence at the top says how many things need your decision. Questions from handed-off work appear there with a recommendation and a reason, and work that needs nothing from you is listed under **Handed off**.

This Japanese screenshot uses fictional demo data captured on 2026-11-30, before the sentence and **Handed off** were added. A fresh installation shows the folder chooser instead. Details that a CLI cannot provide remain unknown.

## Workspace

![Workspace: 1. Session list, 2. Conversation, 3. Change review](screenshots/03-workspace-session.png)

1. **Left: sessions** — Switch conversations and move between tasks.
2. **Center: conversation and terminal** — Send requests, read replies, and interact with the CLI.
3. **Right: changes** — Inspect diffs, history, and details for the focused pane.

Sessions open in the workspace. Arrange sessions from different repositories and branches in tabs and split panes in one window. Closing a tab or pane doesn't stop the agent; only **Stop** does. The right panel (changes, history, details) follows the focused pane. From a pane you can open its working folder in Cursor, VS Code, a terminal, or Finder.

Opening or resuming a conversation from a project or task page uses that page's pane. Opening one from the sidebar uses the focused page. If the conversation is already displayed, yoke switches to its pane. A resumed conversation continues in the pane that showed it before, if that pane is still open. Explicit split actions, such as ⌘-click, let you keep the page beside the conversation.

To switch CLIs during a task, choose **Continue with Codex** from the pane's **⋯** menu (or **Continue with Claude Code** when using Codex). Review or edit the handoff note, then start a new session in the same task and working folder. The conversation is carried over as a note; add any decisions you need to preserve. The original session stops after the new CLI starts, unless you turn that option off.

Hover over a message or reply to show its buttons at the top right: copy, branch, and bookmark. Copy takes the full text, including folded parts (replies are copied as Markdown).

To branch from a point in a chat, hover over a message or reply and choose **Branch from here**. Review or edit the conversation text through that message, then choose **Open branch**. A new conversation opens beside the original with your choice of Claude Code or Codex. Both chats share the task and the working folder's current files. The original keeps running. Files are not rolled back, and images, tool results, and internal CLI state are not copied; add any needed details before launching.

Close every tab and you get the penguin playground. Click an empty spot to drop a fish, click the penguin to pet it, or drag to pick it up. **Catch fish** is a 30-second game: move with the mouse or ←→, jump with a click or Space, and press Esc to quit. Running sessions and **New work** stay on the same screen. With macOS **Reduce motion** on, things move only when you touch them.

### Work from the keyboard

| Keys | Action |
| --- | --- |
| ⌘N | New work |
| ⌘P or ⌘K / ⇧⌘P | Quick open (type to include files in the working folder) / command palette (⌘Enter splits right; files open in a new tab) |
| ⌘T | New tab |
| ⇧⌘T | Reopen the closed tab or pane |
| ⌘D / ⇧⌘D | Split right / split down |
| ⌘W | Close pane (the tab if it is the last pane) |
| ⌘1–⌘9 | Switch tabs (⌘9 is the last tab) |
| ⇧⌘] / ⇧⌘[ or ⌃Tab / ⌃⇧Tab | Next / previous tab |
| ⌥⌘] / ⌥⌘[ | Next / previous tab inside the page (← → on a tab) |
| ⌥⌘←↑↓→ | Adjacent pane |
| ⇧⌘↩ | Maximize / restore pane |
| ⌘F | Find in the chat or terminal |
| ⌘J | Next session needing attention |
| The key you set | Call yoke from any app (Settings → General → Keyboard) |
| ⌥⌘T / ⌥⌘E | Shell / editor in the focused pane's working folder |
| ⌃` | Chat / terminal |
| ⌘B / ⇧⌘I | Side menu / assistant |
| ⌃⌘1–⌃⌘8 | Switch screens |
| ⇧⌘W | Close the window (the app and sessions keep running) |
| f / ⌘L | Hints: letters on every clickable item; type them to press it (with ⇧ for ⌘-click, with ⌥ for the right-click menu) |
| ? | All keyboard shortcuts |

### Reopen a closed tab

press ⇧⌘T to bring back the tab or pane you closed last, in its original layout. Shells and editors exit when closed, so they aren't restored.

### Comment on a diff

open a file in **Changes**, hover over a line, and press the button to the left of its line numbers. To comment on several lines, select the text and choose **Comment**. Comments collect in the destination session's message box and are sent together with your message.

### Separate windows

right-click a tab → **Open in a separate window** to move it to a new window. Closing that window moves its tabs back to the main window; sessions keep running, and the window reopens in the same place after a restart. In the overview layouts, drag the borders between tabs to resize them (double-click to even them out).

### Stop Claude Code's folder-trust prompt

yoke creates a new working folder for each piece of work, so Claude Code asks whether you trust each one. Run `claude` once in the folder that holds them (`~/dev/worktrees` by default, or the one set in Settings) and choose **Yes, I trust this folder**; folders inside it won't ask again. Auto mode chosen on a task launches right away from **Start** (auto written in an agent's arguments still shows the launch review).

### Agents

an agent decides who does the work, meaning how it works and talks. Press **Create**, pick one of the **Example behaviors** (Craftsperson, Teacher, Tough reviewer, or Sounding board), edit it, and save. New agents also read the project's `CLAUDE.md` and skills (**Context to load** is **Repository settings too**), along with the repository's permissions and hooks. Keep project rules in `CLAUDE.md`, how-tos in `.claude/skills`, and rules only you should see in the library with **Always pass** on. Existing agents keep their settings. If you start with an agent set to **Only what you select**, yoke tells you that it doesn't read the project's `CLAUDE.md` or skills.

### Hand off

Turn on **Hand off** in **New work** and a lead AI plans the work and gives each step to a worker AI. You're only asked when it's something only you can decide. yoke judges whether each step passes and whether the whole task is complete; an AI saying it's done isn't enough. It's off by default and uses more of your quota than a normal start.

1. Write your request, and choose a playbook if you want one. Turn on **See the plan first**, **Check before it's done**, or **Confirm each worker** only if you want a closer look.
2. When something needs your decision, it shows in the **Attention** count, on **Home**, and in a notification. Press **Look and decide** to see the question, the recommendation, the reason, the trade-off, and any pictures to compare on one screen.
3. Pick your answers and press **Go ahead**. Anything you write in **Anything to add** is passed on to the next worker word for word. To have it redone, write what to change and press **Ask for changes**.
4. Follow along under **Handed off** on Home or **Progress** in the task. You're told if the work stops; press **Continue** or **Ask it to continue** to pick up where it left off.

The AI is told to ask each time before merging to main, pushing, publishing, deleting, or sending anything out, unless you asked for it. This is an instruction to the AI; yoke doesn't block those actions. To block them for certain, use the CLI's permission settings.

Set each step's worker and checks in advance under **When handed off** in a playbook step. This works with Claude Code. Codex can't reach yoke from its default sandbox, so use a normal start.

### Playbooks

a playbook describes how a piece of work proceeds: its steps, when each one is done, and when the whole work is done. Six are included from the start (Bug fix, New feature, Small change, Refactoring, Security fix, and Prototype). Edit them freely and archive the ones you don't use under **Library** → **Playbooks**, or create your own there. Choose one in **New work** to copy it to the task; its steps go into the plan's “Next” the first time the task starts in a working folder. Later edits to the playbook don't affect work already started.

### The included writing rules

ten rules for writing development documents are included from the start, in Japanese only: pull requests, review comments, issues, commit messages, decision records (ADRs), READMEs, runbooks, design docs, incident reports, and progress updates. You can edit both the guidance and the templates under **Library** → **Rules**. To use one, select it in an agent or turn on **Always pass**. Claude Code gets only its name and when to use it, and reads the body when needed. Codex gets the full text, so choose only what you use. Updating yoke doesn't change a rule whose title or body you've edited.

### Bookmarks and effort

hover over a message and press the bookmark button; the bookmark at the top right of the chat and the task page's **Bookmarks** card take you back to it. Choose **effort** in a task's launch settings (passed to Claude Code as `--effort`) or below the chat input (sends `/effort`; it shows the value sent from there or set at launch, otherwise “default”). Codex has no effort setting.

## Review and put work away

Tasks do not have a status field. Tasks whose response or session has ended appear under **Needs review** on Home.

1. Open **Changes** in the task or right panel and check the diff and its comparison base.
2. Continue the conversation if more work is needed.
3. Choose **Archive** once you have reviewed the result. You can also clean up the working folder.

> Closing a pane, stopping a CLI, and archiving a task are separate actions. Closing a pane keeps the CLI running. A response or process ending does not automatically archive the task.

## Read usage with its source

![Usage keeps session observations separate from account history and limits](screenshots/13-usage.png)

| Display | Meaning | How to read it |
| --- | --- | --- |
| Session and daily tokens | Usage observed for the relevant runs | Coverage may be partial |
| Account history and limits | Account-wide information from the CLI | Never add it to session usage |
| Estimated cost | An estimate reported by the CLI | It is separate from a final bill |
| Unavailable or “—” | Not yet obtained or unsupported | It does not mean zero |

The screenshot shows fictional demo values. Check each value's source, retrieval time, and coverage. [Detailed definitions (Japanese)](06-usage-and-dashboard.md) explain the aggregation rules.

## Use yoke from your phone

From a phone browser you can view sessions and conversations, send instructions, stop a session, answer approvals and questions, and start new work. While a session is working, you can also see what it is doing now and what is left in its plan. Agents keep running on your Mac.

Your phone reaches the Mac over [Tailscale](https://tailscale.com/download), a network of only your own devices. Nothing is exposed to the internet.

Once per Mac:

1. Install Tailscale on your Mac and phone, and log in with the same account.
2. In yoke, turn on **Use from your phone** under **Settings → General → Phone**.
3. Run the command shown (`tailscale serve --bg 47615`) in a terminal on your Mac. The first time, a Tailscale page opens to allow HTTPS. Your Mac's name goes into public certificate logs permanently. If it contains your own name or anything private, change it in the Tailscale admin console first.
4. Return to yoke and press **Use this name**.

For each phone:

1. Press **Register a phone** and scan the QR code with your phone's camera. It works once, within 5 minutes.
2. Press **Ask to register** on the phone.
3. Check that both screens show the same four-digit number, then press **Register** on the Mac.

After that, just open the same address (`https://<your-mac>.ts.net/`) on your phone. To stop, turn off **Use from your phone** and run `tailscale serve --https=443 off`. The phone screen doesn't open through Tailscale Funnel, which exposes services to the internet.

A registered device can answer approvals, which means it can run commands on this Mac. Register only your own devices. Press **Remove** in the same place to remove one.

You can also get alerts, so you notice approvals and questions. On the phone's list, press **Alerts** at the top right, then **Get alerts**. An alert arrives when something goes unanswered for 20 seconds, and shows only the kind and the task name. It is encrypted, so the Apple or Google server it passes through can't read it.

On iPhone and iPad, first tap Share → Add to Home Screen, then register from yoke on your Home Screen. A registration made in Safari doesn't carry over, so show a new code and type it in.

Codex sessions can only be viewed and stopped, because yoke can't tell whether Codex is waiting for approval. Start work with agents that loosen permissions from the Mac. The screen isn't available while the Mac sleeps or yoke is closed.

## yoke-cli

`yoke-cli` operates a running yoke from scripts and AIs. Add it to your PATH under **Settings → CLI → yoke-cli**, then run `yoke-cli --help`. Add `--json` for machine-readable output. Operations that start processes or change things outside yoke ask for confirmation on screen when they come from a session started by yoke.

## Checks

```bash
npm run check       # type check, text check, frontend and Rust tests (with fixture CLIs and the real bridge), documentation, Schema, ER, diagrams
npm run lint:rust   # rustfmt and clippy (-D warnings)
```

To work in a separate worktree, run `npm run worktree:new -- <name>`. It creates `yoke-<name>/yoke` under `~/dev/worktrees` (the default location for working folders made in yoke) on a new branch from main, shares node_modules, and reuses main's built `target/debug` through an APFS clone (first build about 6 min → under 1 min). Use `--from <worktree>` to copy from another one. `.cargo/config.toml` sets cargo's `MACOSX_DEPLOYMENT_TARGET` to match tauri; change it together with `minimumSystemVersion` in `src-tauri/tauri.conf.json` ([DEC-20261212-reuse-build-cache](adr/DEC-20261212-reuse-build-cache.md), [DEC-20261226-worktree-location](adr/DEC-20261226-worktree-location.md)).

User-visible text is written in both languages side by side, and `npm run check:i18n` fails if English is missing. See [docs/19-english-plan.md](19-english-plan.md) (Japanese).

Checks with the real CLIs (these call models; run in a temporary folder):

```bash
cargo build -p yoke-bridge
cargo run -p yoke-core --example real_check -- codex  /tmp/yoke-real-codex    # start/stop and read the account (no model calls)
cargo run -p yoke-core --example real_check -- claude /tmp/yoke-real-claude   # short request → response finished → /exit
cargo run -p yoke-core --example real_check -- claude-resume /tmp/yoke-real-claude  # resume the conversation and check approvals
```

Start with `YOKE_DATA_DIR=/absolute/path` to keep test data apart from your real data.

## How it works

- CLIs are started in a PTY with an executable and an argument list, never through a shell string. Processes and terminals survive screen changes.
- For Claude Code sessions started from yoke, status and usage come from `--settings` (hooks, status line) and environment variables (OpenTelemetry). Existing settings files aren't rewritten and existing hooks keep working. Hooks only observe. The exception is approvals and questions: only the answer a person presses in chat is returned (Claude Code 2.1.332 or later).
- "Needs approval" and "Response finished" are decided only from official signals (hooks), not by matching terminal output. A finished response doesn't complete a task.
- Codex runs its own TUI in a PTY. Only account usage limits and history are read, through a read-only app-server (not assigned to PTY sessions).
- Values that weren't obtained are shown as "Not available" or "—", never as 0. Measured tokens, costs estimated by the CLI, plan usage limits, and actual bills are kept separate.
- Data stays on this Mac (`~/Library/Application Support/app.yoke.desktop/`) as SQLite and Markdown, unencrypted. Full terminal output and the text of prompts sent from the terminal or chat aren't saved (text you register in yoke, such as a task's request, is).

## Layout

```text
src/                  React + TypeScript (screens, xterm.js terminals, IPC client)
src-tauri/            Tauri host (limited IPC commands, windows, menus, notifications, native dialogs)
crates/yoke-core/     Domain (pure), SQLite, adapters (PTY, Git, Claude, Codex, receiver, OTLP), use cases
crates/yoke-bridge/   Small binary called by Claude Code hooks and status line; forwards to the local receiver
crates/yoke-cli/      Command-line client for a running yoke
crates/yoke-i18n/     Display language and the text macros
docs/ contracts/ examples/ design/ tools/   Documentation, contracts, fixtures, assets, checks
```

## Related documentation

The specifications, decision records, and code comments in this repository are in Japanese.

- Verification results (Japanese): [11-acceptance-results.md](11-acceptance-results.md)
- Decision records (ADR): [docs/adr/](adr/TEMPLATE.md) (list and unverified items: [docs/13-decisions-and-open-questions.md](13-decisions-and-open-questions.md))
- Specifications: [docs/INDEX.md](INDEX.md)
- Technical diagrams (Japanese): [architecture and data flows](03-architecture.md), [ER diagrams and observation flow](04-data-and-events.md)
