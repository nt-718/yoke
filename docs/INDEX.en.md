# Your AI work, in one place.

yoke is a Mac app for launching and managing Claude Code and Codex CLI by project and task. Keep conversations side by side, find work that needs your attention, and review changes in one window.

[Read the guide →](22-usage.en.md) · [Explore the architecture →](03-architecture.en.md)

macOS 14 or later · Apple Silicon · Uses the Claude Code / Codex CLIs you have installed and signed in to

![The workspace keeps a conversation and its changes side by side](screenshots/03-workspace-session.png)

The screenshot uses fictional demo data captured on 2026-11-30. The guide describes current behavior, including changes made since then. Screenshots are in Japanese.

## Find your starting point

[Browse all documents by category and keyword →](guide-map.en.md)

- [Start using yoke](22-usage.en.md) — Set up, send your first request, arrange conversations, and review changes.
- [Understand the architecture](03-architecture.en.md) — How the UI, Rust host, and CLIs fit together and exchange data.
- [Contribute](../CONTRIBUTING.en.md) — Set up development, run checks, and maintain the code and specifications.

## From request to review

![Choose a folder, write a request, work with the CLI, then review and archive](diagrams/first-task.svg)

A **project** groups your work. A **task** holds a request. A **session** is a conversation with a CLI. You can hand a task to another CLI or open multiple conversations for it. A finished response, an exited process, and an archived task are separate events.

## What you can do

| Goal | Where | Read more |
| --- | --- | --- |
| See parallel work and requests for your attention | Dashboard | [Screen specifications (Japanese)](02-screens-and-flows.md) |
| Keep conversations and changes side by side | Workspace | [User guide](22-usage.en.md#workspace) |
| Check usage and account limits with their sources | Usage | [Usage definitions (Japanese)](06-usage-and-dashboard.md) |
| Organize rules, skills, memories, and playbooks | Library | [Memory and rules (Japanese)](07-memory-and-rules.md) / [Skills (Japanese)](08-skills-and-profiles.md) |
| Find the code behind a screen element | Component specifications | [Component index (Japanese)](components/INDEX.md) |

## Your data and the CLIs

yoke stores its managed data on this Mac. Model execution and authentication belong to the CLIs you installed. Connections from those CLIs to model services follow their own settings.

Unavailable values stay unknown; they are not shown as zero. Account-wide limits and history are kept separate from observations for individual sessions. See the [architecture](03-architecture.en.md#storage-and-ownership) for storage boundaries.

## Specifications and references

Detailed specifications and decision records are in Japanese. The [complete documentation index](INDEX.md#仕様と設計の一覧) links to requirements, screen specifications, data contracts, testing, and release procedures.

- [Source setup and checks](../CONTRIBUTING.en.md)
- [Requirements and scope (Japanese)](00-product-and-scope.md)
- [Data model and ER diagrams (Japanese)](04-data-and-events.md)
- [Decision records (Japanese)](13-decisions-and-open-questions.md)
- [Verification results and limits (Japanese)](11-acceptance-results.md)
- [Managed tasks: delegation and completion checks (implemented; real-model checks remain, Japanese)](25-task-orchestration.md)
- [Security policy](../SECURITY.md) / [MIT License](../LICENSE)
