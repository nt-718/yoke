# yoke

[日本語](README.md)

A macOS desktop app for launching and managing Claude Code and Codex CLI sessions by project and task. Arrange conversations in tabs and split panes, review changes, track usage, manage rules, skills, memories and agents, and run automations. Models and authentication stay with your installed CLIs.

![Demo workspace, captured 2026-11-30](docs/screenshots/03-workspace-session.png)

This reference image uses fictional data. See the [capture notes and other images](docs/screenshots/README.md).

## Try from source

Requires macOS 14 or later on Apple Silicon, Xcode Command Line Tools, Node.js from [.node-version](.node-version), and Rust from [rust-toolchain.toml](rust-toolchain.toml). Install and sign in to Claude Code or Codex separately for real sessions.

```bash
npm ci
npm run dev
```

Development uses `.dev-data/` inside this checkout, separate from the installed app. Start with **Choose folder**, enter a request, and launch. **Settings → Diagnostics → Mode** offers fictional demo data.

Run `npm run build` for a local app at `target/release/bundle/macos/yoke.app`. The build is not signed or notarized.

## Guides

Open [docs/html/en/index.html](docs/html/en/index.html) in a browser to read the illustrated HTML documentation. The complete site is saved in [docs/html/](docs/html/) and tracked in Git. You can also preview it with `npm run docs:dev` at `http://127.0.0.1:4174/` (choose **English** in the header). After editing the Markdown sources, run `npm run docs:build` to update the saved HTML.

- [Usage, shortcuts, and yoke-cli](docs/22-usage.en.md)
- [Architecture and data flows](docs/03-architecture.md) / [ER diagrams](docs/04-data-and-events.md) (Japanese)
- [Documentation index](docs/INDEX.md) / [decision records](docs/13-decisions-and-open-questions.md) (Japanese)
- [Contributing and checks](CONTRIBUTING.en.md) / [security reports](SECURITY.md)
- [Public source and releases](docs/21-open-source-release.md) (Japanese)

Available observations depend on the CLI version and account. Unknown values remain distinct from zero. Account-wide usage is kept separate from session usage. A completed reply, a stopped process, and an archived task are separate states.

## Data

yoke stores its management data locally in SQLite and Markdown without encryption. The installed app uses `~/Library/Application Support/app.yoke.desktop/`. Registered text, such as task objectives, is saved; complete terminal output and terminal input history are not. Chat views read the CLI's own conversation logs. The CLIs contact their model services, and explicit Git, issue and phone-notification features follow their settings. See the [data and security design](docs/09-security-and-operations.md).

## License

[MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for palette attribution and dependency notices.
