# Architecture

The UI is your entry point, the Rust host manages execution and storage, and the CLIs talk to models. Start with these three roles, then follow the process, launch, observation, and storage boundaries.

[日本語](03-architecture.md)

## The big picture: UI, host, and CLI

![The UI calls scoped host commands; the host manages CLIs and local storage](diagrams/system-overview.svg)

| Layer | Responsibility | Boundary |
| --- | --- | --- |
| UI: React / xterm.js | Inputs, conversations, terminal display, and review | Uses scoped IPC instead of directly operating files or CLIs |
| Host: Tauri / yoke-core | Launch, stop, PTYs, state decisions, and storage | Keeps processes alive independently of UI panes |
| CLIs: Claude Code / Codex | Model conversations, authentication, and tool execution | Separate processes using their own network settings |

**Follow three separate paths:** terminal input and output travel through PTYs; state and usage arrive as structured observations; managed data goes to SQLite and Markdown. Terminal text is not used to guess approval or success. Existing CLIs own their model loops and authentication.

## Detailed process boundaries

The detailed diagrams below describe the implementation as of 2026-12-12 and have Japanese labels. Their editable Mermaid sources are linked beside them. See the [data model and ER diagrams (Japanese)](04-data-and-events.md) for record ownership and observation aggregation.

![Detailed architecture and process boundaries](diagrams/architecture.svg)

[Open SVG](diagrams/architecture.svg) / [Mermaid source](diagrams/architecture.mmd)

The outer boxes separate the WebView and the Tauri host. `yoke-core` runs as a library inside the host. The CLIs, bridge, app-server, and `yoke-cli` run as separate processes.

Claude Code hooks, status line, and OTLP observations are tied to runs started by yoke. Codex's read-only app-server reads account limits and history separately from its TUI. Those account values are not assigned to individual PTY runs. CLI differences are represented as capabilities.

`yoke-cli` connects to `<data-root>/control.sock`, separately from the observation HTTP receiver. The host checks the user, and requests from managed runs also pass control-token and permission checks. See [CLI control (Japanese)](15-cli-control-plan.md).

## Stack and dependency direction

| Area | Implementation | Responsibility |
| --- | --- | --- |
| Desktop | Tauri 2 | Windows, scoped IPC, native menus, and notifications |
| UI | React / TypeScript / Vite | Screens and client display state |
| Terminal | xterm.js / portable-pty | Browser display / host PTY and process I/O |
| Host | Rust | Use cases, process supervision, Git, files, and collectors |
| Storage | SQLite / rusqlite / Markdown | Managed records, observations, indexes, and knowledge |
| CLI integration | yoke-bridge / yoke-cli | Observation forwarding / control of the running app |
| Language | yoke-i18n / src/shared/i18n/index.ts | Japanese and English text |

Dependencies flow from views through the IPC client and Tauri commands to `yoke-core::app`. The app layer combines pure domain decisions, adapter side effects, and persistence. The domain layer does not depend on Tauri, SQLite, or CLI execution.

CLI differences live in `adapters/claude.rs` and `adapters/codex.rs`. `app/sessions.rs` coordinates session launch. A shared Supervisor owns the processes; `Db` owns the connection. The core reports UI changes through `UiSink`, implemented by Tauri.

Desktop navigation lives in `src/app/navigation/`. The phone uses `src/mobile/`. Keep `src/shared/` independent of `app/` and `features/` so shared UI can load without the terminal.

## Launch and terminal I/O

![Session launch, PTY subscription, terminal input, and exit sequence](diagrams/session-launch.svg)

[Open SVG](diagrams/session-launch.svg) / [Mermaid source](diagrams/session-launch.mmd)

The diagram shows a successful launch. Failed runs store `failed` and a reason. `operation_requests` uses the request ID to prevent duplicate execution. Closing a pane or removing an output subscription does not stop the CLI; stopping requires a separate command.

PTY output stays as bytes until xterm.js handles it. Batching and backpressure bound the output queue. Input goes only to the selected run, and stop operations target only the managed process group.

Implementation: [session use cases](../crates/yoke-core/src/app/sessions.rs), [PTY Supervisor](../crates/yoke-core/src/adapters/pty.rs), and [terminal registry](../src/features/terminal/registry.ts).

## Display, observations, and persistence

![Separate paths for terminal output, conversation logs, observations, and stored data](diagrams/display-data-flow.svg)

[Open SVG](diagrams/display-data-flow.svg) / [Mermaid source](diagrams/display-data-flow.mmd)

Full terminal output is not saved to SQLite. Chat reads the CLI's own logs and caches them in memory. Prompts are not retained as terminal-send history, but text registered in yoke, such as task requests and knowledge revisions, is stored.

Structured events pass schema, source, and run checks before idempotent storage, projection updates, and UI notification. A `domain:changed` event carries a cursor and entity identity; the UI fetches the relevant snapshot again, including on initial display.

Chat input also goes through the PTY. Supported Claude Code approvals and questions use a separate path: a person answers in the UI, the core holds the answer in memory, and the bridge obtains it through `/v1/decision` for the hook response. The app does not infer approval results from terminal output.

Observation receivers bind to a dynamic port on `127.0.0.1` and require short-lived run tokens. Official OTLP/HTTP protobuf input is separate from yoke's normalized JSON receiver. Existing OpenTelemetry destinations are not silently replaced.

The phone screen uses a separate listener on a fixed loopback port that is off by default. Only devices registered by a person at the Mac can call the operations on its allowlist.

## Storage and ownership

The default base is `~/Library/Application Support/app.yoke.desktop/`. `real/` and `demo/` keep separate databases and managed files. `YOKE_DATA_DIR` changes that base; development uses the checkout's `.dev-data/`.

| Path relative to a mode's data root | Contents |
| --- | --- |
| `yoke.sqlite` | Managed metadata, observations, usage, knowledge index, and revisions |
| `knowledge/`, `skills/` | App-managed content and skills |
| `runtime/` | Temporary run settings and integration files |
| `worktrees/` | App-managed Git worktrees; configured locations are also supported |
| `backups/` | Database backups and recovery data |
| `control.sock` | Unix domain socket for controlling the running app |

The data is not encrypted. CLI conversation logs, existing instructions, skills, and tools keep their original locations. `source_kind` identifies the authoritative content source. Revision bodies are for recovery; the optional FTS5 index is derived data. A recovery journal helps reconcile content and database projections after a crash.

## Find the implementation

| Location | Start here for |
| --- | --- |
| [src/app](../src/app) | App shell, menus, and shutdown |
| [src/features](../src/features) | Screens, workspace, chat, and terminal |
| [src-tauri/src/lib.rs](../src-tauri/src/lib.rs) | Registered Tauri commands and host entry point |
| [crates/yoke-core/src/app](../crates/yoke-core/src/app) | Use cases and core coordination |
| [crates/yoke-core/src/domain](../crates/yoke-core/src/domain) | Pure state, aggregation, and configuration decisions |
| [crates/yoke-core/src/adapters](../crates/yoke-core/src/adapters) | CLI, PTY, Git, and file side effects |
| [crates/yoke-core/src/persistence](../crates/yoke-core/src/persistence) | SQLite and the implemented migrations |

## Keep the diagrams current

When IPC, process, CLI integration, or storage boundaries change, edit the corresponding `docs/diagrams/*.mmd` and implementation links, then run `npm run docs:diagrams`. `npm run check:docs` checks syntax and source-to-SVG hashes. Schema or ownership changes also require updating the [data model and ER diagrams (Japanese)](04-data-and-events.md).

Ports allow a future daemon or remote Supervisor without making V1 a distributed system. API-native conversation views and additional CLIs remain separate extensions; see the [Japanese architecture reference](03-architecture.md#v2への境界).
