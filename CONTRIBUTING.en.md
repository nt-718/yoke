# Contributing

Prepare an isolated development environment, make the change, update its documentation, and verify the behavior. Choose checks for the boundary being changed.

## Follow a change from request to evidence

![Follow a change from request to evidence](docs/diagrams/development-loop.svg)

- Keep development data separate from normal usage and use reproducible fixtures.
- Update the matching screen, IPC, data, and language documentation with the change.
- Documentation changes use check:docs and test:tooling. Product changes also need the relevant build and real environment checks.

[日本語](CONTRIBUTING.md)

## Set up

Building the desktop app requires macOS 14 or later on Apple Silicon, Xcode Command Line Tools (`xcode-select --install`), Python 3.9 or later, Node.js from [.node-version](.node-version), and Rust from [rust-toolchain.toml](rust-toolchain.toml).

```bash
npm ci
python3 -m venv .venv
.venv/bin/python3 -m pip install -r requirements-dev.txt
npm run dev
```

Development uses `.dev-data/` inside each checkout, separate from the installed app. Set an absolute `YOKE_DATA_DIR` to override it. Use demo mode or fixture CLIs for verification. Tests do not call models. To connect the CLI to the development instance:

```bash
YOKE_DATA_DIR="$PWD/.dev-data" target/debug/yoke-cli status
```

## Check a change

The full check also requires Lean 4.37.0, pinned in [lean-toolchain](verification/lean/lean-toolchain). With Elan installed, run `elan toolchain install leanprover/lean4:v4.37.0`. Lean is a development verification dependency; the distributed application does not include it.

```bash
npm run check
npm run lint:rust
npm run build:web
```

For documentation changes, run `npm run check:docs` and `npm run test:tooling`. The Python Schema validator is required; checks fail when it is missing. GitHub's `Checks` workflow runs these checks on pull requests and changes to main. Report real-CLI and native macOS verification separately from fixture results.

When changing activity, approval, tool-completion or notification decisions, run `npm run check:lean` for proofs, axiom auditing and kernel replay, `npm run test:lean-gates` for rejection checks, and `npm run test:conformance` to compare the production Rust functions with Lean. The [verification README](verification/lean/README.md) (Japanese) describes the properties, cases and unsupported inputs. CI checks FV-A01–14 and `lake check` on Ubuntu and runs Rust/Lean comparisons on macOS, requiring every covered approval hook to be exercised.

## Keep documentation current

Read the HTML documentation with `npm run docs:dev` (`http://127.0.0.1:4174/`). `docs/html/` is generated output and is not committed. `check:docs:site` checks that the site builds from the sources and that its references resolve. See the [documentation authoring guide (Japanese)](docs/site/README.md) for page mappings, shared presentation, diagrams, and screenshot dates.

The [documentation index](docs/INDEX.md) leads to the current design. ADRs record reasons and history; search them with `npm run decisions -- <words>`. Update the current specification when changing behavior. Generate the exact [Tauri argument list](docs/generated/tauri-commands.md) with `npm run docs:generate`; describe payloads and results in the [IPC contract](docs/14-ipc-contract.md).

For UI changes, run `node tools/checks/check-components.mjs --changed`, update the affected component documents, and regenerate the open findings list with `npm run docs:generate`. User-visible strings use Japanese and English side by side; see the [translation rules](docs/19-english-plan.md).

Edit diagram sources in `docs/diagrams/*.mmd` and run `npm run docs:diagrams` to regenerate SVGs. Chrome or Chromium is required (`CHROME_BIN` overrides its location). Documentation checks validate diagram syntax and source hashes. Database changes also require matching ER sources and supporting-table documentation; checks compare them against all applied migrations.

## Report a problem

Use [Issues](https://github.com/nt-718/yoke/issues) for ordinary bugs. Include reproduction steps, expected behavior, OS and CLI versions, and a minimal anonymized example. Do not attach real conversations, credentials, unrelated project source code, or personal paths. Follow [SECURITY.md](SECURITY.md) for private vulnerability reports.

Pull requests should explain the problem, resulting behavior, validation, and remaining limitations. Contributions are distributed under the [MIT License](LICENSE).

This repository's history starts from an exported source snapshot without the earlier private development history. Do not bring commits over from the earlier private repository. Run `npm run check:public` for every change. See [development after publication](docs/21-open-source-release.md#公開後の開発dec-20261213-public-repo-as-source) (Japanese).
