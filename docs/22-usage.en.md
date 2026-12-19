# Using yoke

[日本語](22-usage.md)

A macOS desktop app for launching and managing the Claude Code and Codex CLIs by project and task. It covers a dashboard, terminals, usage, change review, a library of rules, skills, tools, memories, and playbooks, agents, and automations. yoke doesn't build its own agent, terminal engine, or authentication: it uses the CLIs you have installed and logged in to.

The specifications, decision records, and code comments in this repository are in Japanese.

- Implementation status: [IMPLEMENTATION_STATUS.md](../IMPLEMENTATION_STATUS.md)
- Decision records (ADR): [docs/adr/](adr/TEMPLATE.md) (list and unverified items: [docs/13-decisions-and-open-questions.md](13-decisions-and-open-questions.md))
- Specifications: [docs/INDEX.md](INDEX.md)
- Technical diagrams (Japanese): [architecture and data flows](03-architecture.md), [ER diagrams and observation flow](04-data-and-events.md)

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

On first launch the dashboard only offers **Choose folder** (no made-up values are shown). Choose a repository folder, write what you want done, and press **Start**. The task name and branch (`yoke/…`) are filled in for you; open the details to change them.

To look around with sample data, go to **Settings → Diagnostics → Mode**. Demo data is kept in a separate database.

⌘N, the project header, and the task list all open the same **New work** dialog. To register a task first, expand the summary below the request and set **Where to work** to **Choose when starting (create only the task)**, then press **Create**. This also works without a registered repository, and you can register a task using only its name.

To build the app for local use (not signed or notarized):

```bash
npm run build    # target/release/bundle/macos/yoke.app
```

## Language

yoke is available in English and Japanese. By default it follows macOS: Japanese if that is your first language, English otherwise. Change it any time under **Settings → General → Display → Language**, or from the command palette (type `language`). The app, native menus, notifications, and `yoke-cli` all follow this setting.

Text that yoke gives to AIs or writes to files (headings of role instructions and selected knowledge, TASK.md, rules, issue copies, the bundled agent template and skill) uses the language in effect when it is created. Existing files aren't rewritten, and records such as past activity stay in the language they were written in.

## Workspace

Sessions open in the workspace. Arrange sessions from different repositories and branches in tabs and split panes in one window. Closing a tab or pane doesn't stop the agent; only **Stop** does. The right panel (changes, history, details) follows the focused pane. From a pane you can open its working folder in Cursor, VS Code, a terminal, or Finder.

Opening or resuming a conversation from a project or task page uses that page's pane. Opening one from the sidebar uses the focused page. If the conversation is already displayed, yoke switches to its pane. A resumed conversation continues in the pane that showed it before, if that pane is still open. Explicit split actions, such as ⌘-click, let you keep the page beside the conversation.

To switch CLIs during a task, choose **Continue with Codex** from the pane's **⋯** menu (or **Continue with Claude Code** when using Codex). Review or edit the handoff note, then start a new session in the same task and working folder. The conversation is carried over as a note; add any decisions you need to preserve. The original session stops after the new CLI starts, unless you turn that option off.

To branch from a point in a chat, hover over a message or reply and choose **Branch from here**. Review or edit the conversation text through that message, then choose **Open branch**. A new conversation opens beside the original with your choice of Claude Code or Codex. Both chats share the task and the working folder's current files. The original keeps running. Files are not rolled back, and images, tool results, and internal CLI state are not copied; add any needed details before launching.

| Keys | Action |
| --- | --- |
| ⌘N | New work |
| ⌘P or ⌘K / ⇧⌘P | Quick open / command palette (⌘Enter splits right) |
| ⌘T | New tab |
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

**Separate windows**: right-click a tab → **Open in a separate window** to move it to a new window. Closing that window moves its tabs back to the main window; sessions keep running, and the window reopens in the same place after a restart. In the overview layouts, drag the borders between tabs to resize them (double-click to even them out).

**Stop Claude Code's folder-trust prompt**: yoke creates a new working folder for each piece of work, so Claude Code asks whether you trust each one. Run `claude` once in the folder that holds them (`~/dev/worktrees` by default, or the one set in Settings) and choose **Yes, I trust this folder**; folders inside it won't ask again. Auto mode chosen on a task launches right away from **Start** (auto written in an agent's arguments still shows the launch review).

**Agents**: an agent decides who does the work, meaning how it works and talks. Press **Create**, pick one of the **Example behaviors** (Craftsperson, Teacher, Tough reviewer, or Sounding board), edit it, and save. New agents also read the project's `CLAUDE.md` and skills (**Context to load** is **Repository settings too**), along with the repository's permissions and hooks. Keep project rules in `CLAUDE.md`, how-tos in `.claude/skills`, and rules only you should see in the library with **Always pass** on. Existing agents keep their settings. If you start with an agent set to **Only what you select**, yoke tells you that it doesn't read the project's `CLAUDE.md` or skills.

**Playbooks**: a playbook describes how a piece of work proceeds: its steps, when each one is done, and when the whole work is done. Six are included from the start (Bug fix, New feature, Small change, Refactoring, Security fix, and Prototype). Edit them freely and archive the ones you don't use under **Library** → **Playbooks**, or create your own there. Choose one in **New work** to copy it to the task; its steps go into the plan's “Next” the first time the task starts in a working folder. Later edits to the playbook don't affect work already started.

**Bookmarks and effort**: hover over a message and press the bookmark button; the bookmark at the top right of the chat and the task page's **Bookmarks** card take you back to it. Choose **effort** in a task's launch settings (passed to Claude Code as `--effort`) or below the chat input (sends `/effort`). Codex has no effort setting.

## yoke-cli

`yoke-cli` operates a running yoke from scripts and AIs. Add it to your PATH under **Settings → CLI → yoke-cli**, then run `yoke-cli --help`. Add `--json` for machine-readable output. Operations that start processes or change things outside yoke ask for confirmation on screen when they come from a session started by yoke.

## Checks

```bash
npm run check       # type check, text check, frontend and Rust tests (with fixture CLIs and the real bridge), documentation, Schema, ER, diagrams
npm run lint:rust   # rustfmt and clippy (-D warnings)
```

To work in a separate worktree, run `npm run worktree:new -- <name>`. It creates `../yoke-<name>` on a new branch from main, shares node_modules, and reuses main's built `target/debug` through an APFS clone (first build about 6 min → under 1 min). Use `--from <worktree>` to copy from another one. `.cargo/config.toml` sets cargo's `MACOSX_DEPLOYMENT_TARGET` to match tauri; change it together with `minimumSystemVersion` in `src-tauri/tauri.conf.json` ([DEC-187](adr/DEC-187.md)).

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
docs/ contracts/ database/ examples/ design/ tools/   Documentation, contracts, fixtures, assets, checks
```
