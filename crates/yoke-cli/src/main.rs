//! yoke-cli: 起動中の yoke を制御ソケット経由でスクリプト・AIから操作する（docs/15-cli-control-plan.md）。
//! 本体と同じ検証・版管理・イベントを通るよう、要求を送るだけで判断は本体が行う。ファイルはこのコマンドが読み書きし、
//! 本体へは内容だけを渡す（本体に任意のファイルを読ませない）。

mod client;
mod output;

use clap::{Args, Parser, Subcommand, ValueEnum};
use client::CallError;
use output::{kv, s, table, time};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use yoke_i18n::{tr, tr_raw, trf};

// 確認待ち（最大300秒）を含めた、1要求の応答を待つ上限
const CALL_TIMEOUT: Duration = Duration::from_secs(330);

#[derive(Parser)]
#[command(
    name = "yoke-cli",
    version,
    about = tr!(
        "起動中の yoke をスクリプト・AIから操作する",
        "Operate a running yoke from scripts and AIs"
    ),
    after_help = tr!(
        "終了コード: 0 成功 / 1 検証エラー・その他の失敗 / 2 競合 / 3 yoke に接続できない / 4 対象なし / 5 拒否\n\
         yoke が起動したセッションからの起動・送信・停止・再開、エージェント・ルールの変更、プロジェクト・リポジトリの追加、シェル・エディタ・外部アプリを開く操作は、yoke の画面で確認が出ます。\n\
         <target> は run:<ID> / project:<ID> / unit:<ID> / worktree:<ID> / repo:<プロジェクトID>/<名前> です。\n\
         shell・editor・file は main:<target>[|<リポジトリ>] で、その作業場所の本線のクローンを開けます（本線で試すのテスト用）。",
        "Exit codes: 0 success / 1 validation or other failure / 2 conflict / 3 can't connect to yoke / 4 not found / 5 denied\n\
         From a session started by yoke, launching, sending, stopping, resuming, changing agents or rules, adding projects or repositories, and opening shells, editors, or external apps ask for confirmation on the yoke screen.\n\
         <target> is run:<ID> / project:<ID> / unit:<ID> / worktree:<ID> / repo:<projectID>/<name>.\n\
         shell, editor, and file accept main:<target>[|<repository>] to open that place's main clone (for Test in main)."
    )
)]
struct Cli {
    #[arg(help = tr_raw!("結果を JSON（{\"ok\":true,\"data\":…} / {\"ok\":false,\"error\":…}）で出力する（AI・スクリプト向け）", "Print the result as JSON ({\"ok\":true,\"data\":…} / {\"ok\":false,\"error\":…}), for AIs and scripts"))]
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = tr!("本体の版・モード・データフォルダ・稼働中のセッション数・呼び出し元", "yoke's version, mode, data folder, number of running sessions, and the caller"))]
    Status,
    #[command(about = tr!("エージェント（役割の指示・モデル・知識・スキル・ツール）", "Agents (role instructions, model, knowledge, skills, tools)"))]
    #[command(subcommand)]
    Agent(AgentCmd),
    #[command(about = tr!("プロジェクト", "Projects"))]
    #[command(subcommand)]
    Project(ProjectCmd),
    #[command(about = tr!("タスク", "Tasks"))]
    #[command(subcommand)]
    Task(TaskCmd),
    #[command(about = tr!("メモリ・ルール（知識）", "Memories and rules (knowledge)"))]
    #[command(subcommand)]
    Knowledge(KnowledgeCmd),
    #[command(about = tr!("スキル（フォルダの登録・作成・チェック・CLIへの配置・有効/無効）", "Skills (register folders, create, check, deploy to CLIs, enable/disable)"))]
    #[command(subcommand)]
    Skill(SkillCmd),
    #[command(about = tr!("ツール（AIが使うスクリプト・OpenAPI。ファイルを参照するだけで、写さない・実行しない）", "Tools (scripts and OpenAPI definitions AI uses; files are referenced only, never copied or run)"))]
    #[command(subcommand)]
    Tool(ToolCmd),
    #[command(about = tr!("プレイブック（作業の進め方の型：段・終わりの条件。読むだけ。作成・変更は画面で）", "Playbooks (how a piece of work proceeds: steps and done-when conditions. Read only; create and edit them in the app)"))]
    #[command(subcommand)]
    Playbook(PlaybookCmd),
    #[command(about = tr!("チャットのブックマーク（発言に付けた印。DEC-20261218-chat-bookmarks）", "Chat bookmarks (marks on messages. DEC-20261218-chat-bookmarks)"))]
    #[command(subcommand)]
    Bookmark(BookmarkCmd),
    #[command(about = tr!("セッション（CLIの起動・依頼の送信・待機・停止）", "Sessions (launch CLIs, send requests, wait, stop)"))]
    #[command(subcommand)]
    Session(SessionCmd),
    #[command(about = tr!("指示ファイル（CLAUDE.md・ルール）の診断と直し方", "Check and fix instruction files (CLAUDE.md, rules)"))]
    #[command(subcommand)]
    Context(ContextCmd),
    #[command(about = tr!("承認待ち・入力待ち（承認は CLI 本来の画面で人が行う）", "Sessions waiting for approval or input (a person approves in the CLI itself)"))]
    #[command(subcommand)]
    Attention(AttentionCmd),
    #[command(about = tr!("使用量（実測トークン・推定費用・利用枠を混ぜない）", "Usage (measured tokens, estimated cost, and usage limits are kept separate)"))]
    #[command(subcommand)]
    Usage(UsageCmd),
    #[command(about = tr!("ワークスペースの表示（画面の表示だけを変える）", "Workspace display (changes only what the screen shows)"))]
    #[command(subcommand)]
    Workspace(WorkspaceCmd),
    #[command(about = tr!("画面の操作（移動・ペイン・ダイアログへの入力まで。作成・起動・保存は人が押す）", "Screen operations (navigate, panes, filling in dialogs; a person presses create, launch, and save)"))]
    #[command(subcommand)]
    Screen(ScreenCmd),
    #[command(about = tr!("シェルのペイン（開くだけ。入力・終了はできない）", "Shell panes (opening only; no input or quitting)"))]
    #[command(subcommand)]
    Shell(ShellCmd),
    #[command(about = tr!("エディタ（nvim/vim）のペイン", "Editor (nvim/vim) panes"))]
    #[command(subcommand)]
    Editor(EditorCmd),
    #[command(about = tr!("外部アプリ（Cursor・ターミナル・Finder など）", "External apps (Cursor, a terminal, Finder, etc.)"))]
    #[command(subcommand)]
    App(AppCmd),
    #[command(about = tr!("Git の状態・変更・差分・履歴（読むだけ）", "Git status, changes, diffs, and history (read only)"))]
    #[command(subcommand)]
    Git(GitCmd),
    #[command(about = tr!("本線で試す：作業フォルダの今の状態を本線のクローンへ持ち込み（docker などのテスト用）、終わったら元のブランチへ戻す", "Test in main: bring a working folder's current state into the main clone (for tests such as docker), then put main back on its branch"))]
    #[command(subcommand)]
    MainTest(MainTestCmd),
    #[command(about = tr!("作業フォルダ（読むだけ。作成は propose work）", "Working folders (read only; create with propose work)"))]
    #[command(subcommand)]
    Unit(UnitCmd),
    #[command(about = tr!("worktree（読むだけ）", "Worktrees (read only)"))]
    #[command(subcommand)]
    Worktree(WorktreeCmd),
    #[command(about = tr!("課題・PR（GitHub・Backlog。取得だけ）", "Issues and PRs (GitHub, Backlog; read only)"))]
    #[command(subcommand)]
    Issue(IssueCmd),
    #[command(about = tr!("設定（モデルの既定）", "Settings (default models)"))]
    #[command(subcommand)]
    Settings(SettingsCmd),
    #[command(about = tr!("変更案を作る（反映は yoke の画面で人が行う）", "Make a proposal (a person applies it on the yoke screen)"))]
    #[command(subcommand)]
    Propose(ProposeCmd),
    #[command(about = tr!("変更案の一覧・取得・決まるまで待つ", "List, get, and wait for proposals"))]
    #[command(subcommand)]
    Proposal(ProposalCmd),
}

#[derive(Clone, Copy, ValueEnum)]
enum IssueSource {
    Github,
    Backlog,
}

#[derive(Clone, Copy, ValueEnum)]
enum IssueState {
    Open,
    Closed,
    All,
}

#[derive(Subcommand)]
enum IssueCmd {
    #[command(about = tr!("プロジェクトの課題の取得元（GitHubのリポジトリ・Backlogのプロジェクト）", "Where the project's issues come from (GitHub repositories, Backlog projects)"))]
    Sources {
        #[arg(long)]
        project: String,
    },
    #[command(about = tr!("一覧", "List"))]
    List {
        #[arg(long)]
        project: String,
        #[arg(long, value_enum, default_value = "github")]
        source: IssueSource,
        #[arg(help = tr!("GitHub のリポジトリ（owner/name。省略時はプロジェクトのリポジトリ）", "GitHub repository (owner/name; defaults to the project's repository)"))]
        #[arg(long)]
        repo: Option<String>,
        #[arg(help = tr!("GitHub の PR を一覧する", "List GitHub PRs"))]
        #[arg(long)]
        pr: bool,
        #[arg(help = tr!("Backlog のプロジェクトキー", "Backlog project key"))]
        #[arg(long = "backlog-project")]
        backlog_project: Option<String>,
        #[arg(long, value_enum)]
        state: Option<IssueState>,
        #[arg(help = tr!("自分の担当だけ", "Only those assigned to me"))]
        #[arg(long)]
        mine: bool,
        #[arg(help = tr!("検索語", "Search text"))]
        #[arg(long)]
        query: Option<String>,
    },
    #[command(about = tr!("詳細（owner/name#123、AI-320、GitHubのURLなど）", "Details (owner/name#123, AI-320, a GitHub URL, etc.)"))]
    Get {
        #[arg(long)]
        project: String,
        key: String,
    },
}

#[derive(Subcommand)]
enum ProposeCmd {
    #[command(about = tr!("新しい作業（作業フォルダ・タスク・起動）の案。「新しい作業」（⌘N）と同じ処理で反映する。 「この差分のレビュー」など、既にある場所で別のタスクを始めるときは --branch の代わりに --at を使う", "Propose new work (working folder, task, launch), applied the same way as New work (⌘N). To start another task in an existing place, such as reviewing a diff, use --at instead of --branch"))]
    Work {
        #[arg(help = tr!("プロジェクトのID（--at があれば省略できる）", "Project ID (optional with --at)"))]
        #[arg(long, required_unless_present = "at")]
        project: Option<String>,
        #[arg(help = tr!("タスク名", "Task name"))]
        #[arg(long)]
        title: String,
        #[arg(help = tr!("ブランチ（手元にあれば既存、originにだけあれば取得、なければ分岐元から新規）", "Branch (existing if local, fetched if only on origin, otherwise created from the base)"))]
        #[arg(long, required_unless_present = "at")]
        branch: Option<String>,
        #[arg(help = tr!("既にある場所で新しいタスクを始める（作業フォルダは作らない）。差分のレビュー・調査に使う。 project:<ID> / repo:<プロジェクトID>/<名前> / worktree:<ID> / unit:<ID> / run:<ID>（そのセッションの作業フォルダ）。 [yokeの画面: …] の「変更」「ファイル」の対象をそのまま渡せる", "Start a new task in an existing place (no working folder is created), for reviewing diffs or investigating. project:<ID> / repo:<projectID>/<name> / worktree:<ID> / unit:<ID> / run:<ID> (that session's working folder). Targets of Changes and File in [yoke screen: …] can be passed as they are"))]
        #[arg(long, conflicts_with_all = ["branch", "base", "repos", "issues"])]
        at: Option<String>,
        #[arg(help = tr!("起動した後、会話の隣に差分を並べない（--at のときの既定は並べる）", "Don't show the diff next to the conversation after launch (shown by default with --at)"))]
        #[arg(long, requires = "at")]
        no_changes: bool,
        #[arg(help = tr!("分岐元（新しいブランチのとき。省略時は既定のブランチ）", "Where to branch from (for a new branch; defaults to the default branch)"))]
        #[arg(long)]
        base: Option<String>,
        #[arg(help = tr!("リポジトリの名前（複数可。プロジェクトのリポジトリが1つなら省略できる）", "Repository name (repeatable; optional if the project has one repository)"))]
        #[arg(long = "repo")]
        repos: Vec<String>,
        #[arg(help = tr!("依頼文（起動するときは最初のメッセージとして渡す）", "Request (passed as the first message when launching)"))]
        #[arg(long, conflicts_with = "objective_file")]
        objective: Option<String>,
        #[arg(help = tr!("依頼文をファイルから読む（- で標準入力）", "Read the request from a file (- for stdin)"))]
        #[arg(long)]
        objective_file: Option<PathBuf>,
        #[arg(help = tr!("エージェントの名前かID（省略時はプロジェクトの既定）", "Agent name or ID (defaults to the project's)"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(help = tr!("関連する課題キー（複数可）", "Related issue key (repeatable)"))]
        #[arg(long = "issue")]
        issues: Vec<String>,
        #[arg(help = tr!("作るだけで起動しない", "Create without launching"))]
        #[arg(long)]
        no_launch: bool,
        #[arg(help = tr!("この案を出す理由（画面に表示する）", "Why you are proposing this (shown on screen)"))]
        #[arg(long)]
        reason: Option<String>,
        #[arg(help = tr!("決まる（反映・却下など）まで待つ", "Wait until it is decided (applied, rejected, etc.)"))]
        #[arg(long)]
        wait: bool,
        #[arg(help = tr!("待つ上限（秒、300まで）", "Maximum wait (seconds, up to 300)"))]
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    #[command(about = tr!("既存のタスクを起動する案", "Propose launching an existing task"))]
    Launch {
        #[arg(long)]
        task: String,
        #[arg(help = tr!("エージェントの名前かID（省略時はプロジェクトの既定）", "Agent name or ID (defaults to the project's)"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(help = tr!("作業フォルダ: project / repo:<名前> / worktree:<ID> / unit:<ID>（省略時は前回の作業フォルダ）", "Working folder: project / repo:<name> / worktree:<ID> / unit:<ID> (defaults to the last one)"))]
        #[arg(long)]
        workspace: Option<String>,
        #[arg(help = tr!("タスクの目的を最初のメッセージとして渡す", "Pass the task's request as the first message"))]
        #[arg(long)]
        prompt: bool,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    #[command(about = tr!("作業から分かった「覚えておくこと」（メモリ）の案。人が画面で直し、渡すエージェントを選んで保存する", "Propose something worth remembering (a memory). A person edits it on screen, chooses which agents get it, and saves it"))]
    Memory {
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: String,
        #[arg(help = tr!("本文（Markdown、4000文字まで）", "Body (Markdown, up to 4000 characters)"))]
        #[arg(
            long,
            conflicts_with = "body_file",
            required_unless_present = "body_file"
        )]
        body: Option<String>,
        #[arg(help = tr!("本文をファイルから読む（- で標準入力）", "Read the body from a file (- for stdin)"))]
        #[arg(long)]
        body_file: Option<PathBuf>,
        #[arg(help = tr!("元になった作業の runId（その作業をしたエージェントを、渡す先の候補にする）", "runId of the work it came from (its agent is suggested as a recipient)"))]
        #[arg(long)]
        run: Option<String>,
        #[arg(help = tr!("この案を出す理由（画面に表示する）", "Why you are proposing this (shown on screen)"))]
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ProposalStatus {
    Pending,
    Applied,
    Rejected,
    #[value(name = "handed_off")]
    HandedOff,
    Failed,
    Expired,
    All,
}

#[derive(Subcommand)]
enum ProposalCmd {
    List {
        #[arg(long, value_enum, default_value = "all")]
        status: ProposalStatus,
        #[arg(help = tr!("このセッションが作ったものだけ", "Only those made by this session"))]
        #[arg(long)]
        mine: bool,
        #[arg(long)]
        limit: Option<u32>,
    },
    Get {
        id: String,
    },
    #[command(about = tr!("決まる（反映・却下など）まで待つ", "Wait until it is decided (applied, rejected, etc.)"))]
    Wait {
        id: String,
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
}

#[derive(Subcommand)]
enum AgentCmd {
    #[command(about = tr!("一覧（起動回数・最後の起動つき）", "List (with launch counts and last launch)"))]
    List {
        #[arg(help = tr!("アーカイブしたものも出す", "Include archived ones"))]
        #[arg(long)]
        archived: bool,
    },
    #[command(about = tr!("詳細（経歴の集計つき）", "Details (with launch statistics)"))]
    Get { agent: String },
    #[command(about = tr!("スキルと「必要なときだけ」の知識が、直近の起動で呼ばれた回数（未使用を見つける）", "How often skills and “only when needed” knowledge were invoked in recent launches (find unused ones)"))]
    Usage { agent: String },
    #[command(about = tr!("エージェントのファイル（.claude/agents/*.md と同じ形）を取り込む。同じ名前があれば更新する", "Import an agent file (same form as .claude/agents/*.md). Updates an agent with the same name"))]
    Import {
        file: PathBuf,
        #[arg(help = tr!("同じ名前があれば更新せずに失敗する", "Fail instead of updating if the name exists"))]
        #[arg(long)]
        new: bool,
    },
    #[command(about = tr!("エージェントのファイルを書き出す（-o がなければ標準出力へ）", "Export an agent file (to stdout without -o)"))]
    Export {
        agent: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(help = tr!("書き出し先のファイルがあれば上書きする", "Overwrite the output file if it exists"))]
        #[arg(long)]
        force: bool,
    },
    #[command(about = tr!("アーカイブする（過去のセッションの記録は残る。restore で戻せる）", "Archive (past session records are kept; undo with restore)"))]
    Archive { agent: String },
    #[command(about = tr!("アーカイブしたエージェントを戻す", "Restore an archived agent"))]
    Restore { agent: String },
}

#[derive(Subcommand)]
enum ProjectCmd {
    List,
    Get {
        id: String,
    },
    #[command(about = tr!("設定されている場所（基準フォルダ・リポジトリ・CLIの指示や設定のファイル）", "Configured places (base folder, repositories, CLI instruction and settings files)"))]
    Places {
        id: String,
    },
    #[command(about = tr!("フォルダを確かめる（追加しない）。Gitのリポジトリか・中のリポジトリ・追加済みのプロジェクト", "Inspect a folder (doesn't add it): whether it is a Git repository, repositories inside, projects already added"))]
    Inspect {
        folder: PathBuf,
    },
    #[command(about = tr!("フォルダをプロジェクトとして追加する（ファイルは変えない。Gitでないフォルダも可。セッションからは画面で人が許可する）", "Add a folder as a project (no files change; folders without Git are fine; from a session, a person allows it on screen)"))]
    Add {
        folder: PathBuf,
        #[arg(help = tr!("プロジェクト名（省略時はフォルダ名）", "Project name (defaults to the folder name)"))]
        #[arg(long)]
        name: Option<String>,
        #[arg(help = tr!("入れるリポジトリ（inspect の名前。省略時は見つかったものすべて）", "Repositories to include (names from inspect; defaults to all found)"))]
        #[arg(long)]
        repo: Vec<String>,
    },
    #[command(about = tr!("名前・既定のエージェントを変える", "Change the name or default agent"))]
    Update {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(help = tr!("既定のエージェント（名前かID。\"\" で外す）", "Default agent (name or ID; \"\" to clear)"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(help = tr!("今の版（違えば競合。省略時は最新に対して変える）", "Current revision (conflict if it differs; defaults to the latest)"))]
        #[arg(long)]
        expected_revision: Option<i64>,
    },
    #[command(about = tr!("フォルダのリポジトリをプロジェクトに足す（ファイルは変えない。セッションからは画面で人が許可する）", "Add a folder's repositories to the project (no files change; from a session, a person allows it on screen)"))]
    AddRepo {
        id: String,
        folder: PathBuf,
        #[arg(help = tr!("足すリポジトリ（inspect の名前。省略時は見つかったものすべて）", "Repositories to add (names from inspect; defaults to all found)"))]
        #[arg(long)]
        repo: Vec<String>,
    },
}

#[derive(Subcommand)]
enum ShellCmd {
    #[command(about = tr!("開いているシェル・エディタのペイン", "Open shell and editor panes"))]
    List,
    #[command(about = tr!("作業フォルダでシェルを開く（コマンドは入力しない。セッションからは画面で人が許可する）", "Open a shell in a working folder (no commands are typed; from a session, a person allows it on screen)"))]
    Open {
        target: String,
        #[arg(long = "in", value_enum, default_value = "auto")]
        place: Where,
    },
}

#[derive(Subcommand)]
enum EditorCmd {
    #[command(about = tr!("作業フォルダをエディタで開く。ファイルを指定すると、同じ作業フォルダの nvim があればそこで開く", "Open a working folder in the editor. A file opens in an nvim already running for that folder, if any"))]
    Open {
        target: String,
        #[arg(help = tr!("作業フォルダ（Git ならリポジトリ）からの相対パス", "Path relative to the working folder (the repository if Git)"))]
        path: Option<String>,
        #[arg(long, requires = "path")]
        line: Option<u32>,
        #[arg(long = "in", value_enum, default_value = "auto")]
        place: Where,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum AppKind {
    Editor,
    Terminal,
    Finder,
}

#[derive(Subcommand)]
enum AppCmd {
    #[command(about = tr!("開けるアプリと、既定のアプリ", "Available apps and the defaults"))]
    List,
    #[command(about = tr!("作業フォルダ・ファイルを外部アプリで開く（セッションからは画面で人が許可する）", "Open a working folder or file in an external app (from a session, a person allows it on screen)"))]
    Open {
        target: String,
        #[arg(help = tr!("作業フォルダ（Git ならリポジトリ）からの相対パス", "Path relative to the working folder (the repository if Git)"))]
        path: Option<String>,
        #[arg(help = tr!("アプリ（list のID。例 cursor・finder）", "App (ID from list, e.g. cursor, finder)"))]
        #[arg(long, conflicts_with = "kind")]
        app: Option<String>,
        #[arg(help = tr!("アプリの種類（その種類の既定のアプリで開く。省略時は editor）", "Kind of app (opens in the default app of that kind; defaults to editor)"))]
        #[arg(long, value_enum)]
        kind: Option<AppKind>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum DiffKind {
    Unstaged,
    Staged,
    Untracked,
    #[value(help = tr!("基準のコミットから", "Since the base commit"))]
    Base,
}

#[derive(Subcommand)]
enum GitCmd {
    #[command(about = tr!("ブランチ・upstream との差・進行中の操作・stash", "Branch, difference from upstream, operation in progress, stashes"))]
    Status {
        target: String,
        #[arg(help = tr!("リポジトリの名前（複数あるとき）", "Repository name (when there are several)"))]
        #[arg(long)]
        repo: Option<String>,
    },
    #[command(about = tr!("変更したファイル（複数のリポジトリがあればすべて）", "Changed files (in all repositories if there are several)"))]
    Changes { target: String },
    #[command(about = tr!("変更一覧にあるファイルの差分", "Diff of a file in the list of changes"))]
    Diff {
        target: String,
        path: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(help = tr!("省略時は今の状態から選ぶ", "Chosen from the current state if omitted"))]
        #[arg(long, value_enum)]
        kind: Option<DiffKind>,
    },
    #[command(about = tr!("コミットの履歴", "Commit history"))]
    Log {
        target: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    #[command(about = tr!("ブランチの一覧", "List branches"))]
    Branches {
        target: String,
        #[arg(long)]
        repo: Option<String>,
    },
}

#[derive(Subcommand)]
enum MainTestCmd {
    #[command(about = tr!("持ち込めるか・持ち込み中か", "Whether work can be brought in, or is already"))]
    Status {
        #[arg(help = tr!("対象（run:<ID>・unit:<ID>・worktree:<ID> など。作業フォルダでも本線でもよい）", "Target (run:<ID>, unit:<ID>, worktree:<ID>, etc.; a working folder or the main clone)"))]
        target: String,
        #[arg(help = tr!("リポジトリの名前（作業フォルダに複数あるとき）", "Repository name (when the working folder has several)"))]
        #[arg(long)]
        repo: Option<String>,
    },
    #[command(about = tr!("作業フォルダの今の状態（未コミット・未追跡を含む）を本線のクローンへ持ち込む。持ち込み中なら置き換える。本線に変更があれば止まる", "Bring the working folder's current state (including uncommitted and untracked changes) into the main clone, replacing what was brought in before. Stops if the main clone has changes"))]
    Start {
        #[arg(help = tr!("作業フォルダの対象（run:<ID>・unit:<ID>・worktree:<ID>）", "Working folder target (run:<ID>, unit:<ID>, worktree:<ID>)"))]
        target: String,
        #[arg(long)]
        repo: Option<String>,
    },
    #[command(about = tr!("本線のクローンを持ち込む前のブランチへ戻す。持ち込んだ後に本線で変更されたものがあれば止まる", "Put the main clone back on the branch it was on. Stops if anything was changed in the main clone afterwards"))]
    End {
        target: String,
        #[arg(long)]
        repo: Option<String>,
        #[arg(help = tr!("本線が別の所へ移っているとき、本線に触れずに記録だけ消す", "When the main clone has moved elsewhere, clear only the record without touching it"))]
        #[arg(long)]
        forget: bool,
    },
}

#[derive(Subcommand)]
enum UnitCmd {
    List {
        #[arg(long)]
        project: String,
    },
    Get {
        id: String,
    },
}

#[derive(Subcommand)]
enum WorktreeCmd {
    List {
        #[arg(long)]
        project: String,
    },
}

#[derive(Subcommand)]
enum TaskCmd {
    #[command(about = tr!("一覧（既定はアーカイブしていないもの）", "List (not archived by default)"))]
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(help = tr!("アーカイブ済みだけ", "Only archived ones"))]
        #[arg(long, conflicts_with = "all")]
        archived: bool,
        #[arg(help = tr!("アーカイブ済みも含める", "Include archived ones"))]
        #[arg(long)]
        all: bool,
        #[arg(help = tr!("確認待ち（セッションがあり、作業中のものがない）だけ", "Only those awaiting review (has sessions, none working)"))]
        #[arg(long)]
        awaiting: bool,
    },
    Get {
        id: String,
    },
    Create {
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: String,
        #[arg(help = tr!("目的（依頼文）", "Request"))]
        #[arg(long, conflicts_with = "objective_file")]
        objective: Option<String>,
        #[arg(help = tr!("目的をファイルから読む（- で標準入力）", "Read the request from a file (- for stdin)"))]
        #[arg(long)]
        objective_file: Option<PathBuf>,
    },
    #[command(about = tr!("更新（今の版を指定する。違えば競合で失敗する）", "Update (give the current revision; fails with a conflict if it differs)"))]
    Update {
        id: String,
        #[arg(long)]
        expected_revision: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, conflicts_with = "objective_file")]
        objective: Option<String>,
        #[arg(long)]
        objective_file: Option<PathBuf>,
        #[arg(help = tr!("起動に使うエージェントの名前かID（\"\" でプロジェクトの既定。DEC-20261205-task-agent-model-mode）", "Agent name or ID used to launch (\"\" for the project default. DEC-20261205-task-agent-model-mode)"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(help = tr!("起動に使うモデル（例: sonnet、opus。\"\" で既定）", "Model used to launch (e.g. sonnet, opus; \"\" for the default)"))]
        #[arg(long)]
        model: Option<String>,
        #[arg(help = tr!("起動に使う権限モード: default・acceptEdits・plan・auto（\"\" で既定。Claude Code のみ）", "Permission mode used to launch: default, acceptEdits, plan, auto (\"\" for the default; Claude Code only)"))]
        #[arg(long)]
        mode: Option<String>,
        #[arg(help = tr!("起動に使う推論の労力: low・medium・high・xhigh・max（\"\" で既定。Claude Code のみ。DEC-20261218-reasoning-effort）", "Reasoning effort used to launch: low, medium, high, xhigh, max (\"\" for the default; Claude Code only. DEC-20261218-reasoning-effort)"))]
        #[arg(long)]
        effort: Option<String>,
    },
    Archive {
        id: String,
    },
    #[command(about = tr!("お気に入りにする（サイドメニューの先頭に出す。--off で外す。DEC-20261205-favorite-tasks）", "Add to favorites (shown at the top of the side menu; --off removes it. DEC-20261205-favorite-tasks)"))]
    Favorite {
        id: String,
        #[arg(long)]
        off: bool,
    },
}

#[derive(Subcommand)]
enum SettingsCmd {
    #[command(about = tr!("モデルの既定（エージェントにモデルがないとき起動時に使う）。モデルを指定すると変更する（\"\" でCLIの既定）", "Default model (used at launch when the agent has none). Give a model to change it (\"\" for the CLI default)"))]
    DefaultModel {
        #[arg(help = tr!("変更するCLI（変更するとき。省略時は claude_code）", "CLI to change (defaults to claude_code)"))]
        #[arg(long, value_enum)]
        cli: Option<CliKind>,
        #[arg(help = tr!("モデル名（例: sonnet、opus）。省略すると今の値を表示する", "Model name (e.g. sonnet, opus). Shows the current value if omitted"))]
        model: Option<String>,
    },
}

#[derive(Subcommand)]
enum SkillCmd {
    #[command(about = tr!("一覧（Claude Code / Codex への配置数つき）", "List (with deployment counts for Claude Code / Codex)"))]
    List {
        #[arg(help = tr!("名前・説明で探す", "Search by name or description"))]
        #[arg(long)]
        query: Option<String>,
        #[arg(help = tr!("種類で絞る", "Filter by kind"))]
        #[arg(long, value_enum)]
        kind: Option<SkillKindArg>,
        #[arg(help = tr!("アーカイブしたものも出す", "Include archived skills"))]
        #[arg(long)]
        archived: bool,
    },
    #[command(about = tr!("詳細（構造チェック・配置先・CLIでの利用状態）。スキルはIDか名前で指す", "Details (structure check, deployment targets, availability in CLIs). Refer to a skill by ID or name"))]
    Get { skill: String },
    #[command(about = tr!("スキルを作る（種類は「yokeで作成」。Claude Code のエージェントに紐づければ起動時に読み込まれる。それ以外は deploy で配置）", "Create a skill (managed by yoke). Linked to a Claude Code agent, it loads at launch; otherwise use deploy"))]
    Create {
        #[arg(help = tr!("名前（小文字英数字とハイフン、64文字以内）", "Name (lowercase letters, digits, and hyphens, up to 64 characters)"))]
        #[arg(long)]
        name: String,
        #[arg(help = tr!("いつ使うスキルかが伝わる説明", "Description explaining when to use the skill"))]
        #[arg(long)]
        description: String,
        #[arg(help = tr!("本文", "Body"))]
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(help = tr!("本文をファイルから読む（- で標準入力）", "Read the body from a file (- for stdin)"))]
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    #[command(about = tr!("yokeにコピーを作る（「外部管理」のスキルを編集したいとき。symlinkは含めない）", "Make a copy in yoke (to edit an externally managed skill; symlinks aren't included)"))]
    Duplicate { skill: String },
    #[command(about = tr!("構造チェック（frontmatter・必須項目・参照先・ルート外参照。スクリプトは実行しない）", "Structure check (frontmatter, required fields, references, references outside the root; scripts aren't run)"))]
    Check { skill: String },
    #[command(about = tr!("登録したフォルダを読み直す", "Rescan registered folders"))]
    Scan,
    #[command(about = tr!("同梱の yoke-cli スキル（使い方・JSONの形・承認を代行しないこと）を一覧へ追加する", "Add the bundled yoke-cli skill (usage, JSON format, not approving on your behalf) to the list"))]
    InstallBundled,
    #[command(about = tr!("スキルのフォルダの登録（ファイルは移動・変更しない）", "Registered skill folders (files aren't moved or changed)"))]
    #[command(subcommand)]
    Source(SkillSourceCmd),
    #[command(about = tr!("スキルのファイルの表示・保存", "Show and save skill files"))]
    #[command(subcommand)]
    File(SkillFileCmd),
    #[command(about = tr!("CLIへの配置のプレビュー（書き込まない）。表示された計画IDで deploy する", "Preview deployment to a CLI (writes nothing). Use the plan ID shown with deploy"))]
    DeployPlan(DeployArgs),
    #[command(about = tr!("CLIのスキルのフォルダへ配置する（--plan <計画ID>、または deploy-plan と同じ指定に --yes で1回に）", "Deploy to a CLI's skills folder (--plan <plan ID>, or the same options as deploy-plan with --yes)"))]
    Deploy {
        #[arg(help = tr!("計画ID（deploy-plan の結果）", "Plan ID (from deploy-plan)"))]
        #[arg(long, conflicts_with_all = ["skill", "cli", "to", "project"])]
        plan: Option<String>,
        #[command(flatten)]
        spec: DeployArgsOpt,
        #[arg(help = tr!("プレビューを確認せずに配置する", "Deploy without reviewing the preview"))]
        #[arg(long)]
        yes: bool,
    },
    #[command(about = tr!("配置を外す（削除せず yoke の管理領域へ移す。外部で変更されていれば外さない）。IDは skill get で確認できる", "Undeploy (moved to yoke's managed area, not deleted; not undeployed if changed externally). See the ID with skill get"))]
    Undeploy { deployment_id: String },
    #[command(about = tr!("アーカイブする（一覧とエージェントから外す。ファイルは消さない。CLIへ配置中なら先に undeploy。restore で戻せる）", "Archive (removes it from the list and agents; files are kept. Undeploy first if deployed. Undo with restore)"))]
    Archive { skill: String },
    #[command(about = tr!("アーカイブしたスキルを戻す", "Restore an archived skill"))]
    Restore { skill: String },
    #[command(about = tr!("CLIの設定で有効/無効にするプレビュー（書き込まない）", "Preview enabling or disabling in a CLI's settings (writes nothing)"))]
    TogglePlan(ToggleArgs),
    #[command(about = tr!("CLIの設定で有効/無効にする（--plan <計画ID>、または toggle-plan と同じ指定に --yes で1回に）", "Enable or disable in a CLI's settings (--plan <plan ID>, or the same options as toggle-plan with --yes)"))]
    Toggle {
        #[arg(long, conflicts_with_all = ["skill", "cli", "enable", "disable", "project"])]
        plan: Option<String>,
        #[command(flatten)]
        spec: ToggleArgsOpt,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum SkillKindArg {
    #[value(help = tr!("yokeで作成（原本はyokeの中）", "Created in yoke (the original lives in yoke)"))]
    Managed,
    #[value(help = tr!("既存のフォルダ（登録したフォルダのファイルをそのまま参照）", "Existing folder (references files in the registered folder as they are)"))]
    Native,
    #[value(help = tr!("外部管理（claude.ai同期・管理者の配布。編集不可）", "Managed externally (claude.ai sync or an administrator; can't be edited)"))]
    Vendor,
}

#[derive(Clone, Copy, ValueEnum)]
enum DeployTo {
    #[value(help = tr!("個人（全プロジェクト共通。~/.claude/skills・~/.agents/skills など）", "Personal (all projects; ~/.claude/skills, ~/.agents/skills, etc.)"))]
    Personal,
    #[value(help = tr!("プロジェクト（<プロジェクト>/.claude/skills・.agents/skills）", "Project (<project>/.claude/skills, .agents/skills)"))]
    Project,
}

#[derive(Args)]
struct DeployArgs {
    #[arg(help = tr!("スキルのIDか名前", "Skill ID or name"))]
    skill: String,
    #[arg(long, value_enum)]
    cli: CliKind,
    #[arg(long, value_enum)]
    to: DeployTo,
    #[arg(help = tr!("プロジェクトID（--to project のとき）", "Project ID (with --to project)"))]
    #[arg(long)]
    project: Option<String>,
}

#[derive(Args)]
struct DeployArgsOpt {
    skill: Option<String>,
    #[arg(long, value_enum)]
    cli: Option<CliKind>,
    #[arg(long, value_enum)]
    to: Option<DeployTo>,
    #[arg(long)]
    project: Option<String>,
}

#[derive(Args)]
struct ToggleArgs {
    #[arg(help = tr!("スキルのIDか名前", "Skill ID or name"))]
    skill: String,
    #[arg(long, value_enum)]
    cli: CliKind,
    #[arg(help = tr!("有効にする", "Enable"))]
    #[arg(long, conflicts_with = "disable", required_unless_present = "disable")]
    enable: bool,
    #[arg(help = tr!("無効にする", "Disable"))]
    #[arg(long)]
    disable: bool,
    #[arg(help = tr!("Claude Code でプロジェクトの設定（.claude/settings.local.json）を変えるときのプロジェクトID。省略時は個人の設定", "Project ID to change the project's settings (.claude/settings.local.json) for Claude Code. Defaults to personal settings"))]
    #[arg(long)]
    project: Option<String>,
}

#[derive(Args)]
struct ToggleArgsOpt {
    skill: Option<String>,
    #[arg(long, value_enum)]
    cli: Option<CliKind>,
    #[arg(long, conflicts_with = "disable")]
    enable: bool,
    #[arg(long)]
    disable: bool,
    #[arg(long)]
    project: Option<String>,
}

#[derive(Subcommand)]
enum SkillSourceCmd {
    #[command(about = tr!("登録したフォルダ", "Registered folders"))]
    List,
    #[command(about = tr!("CLIの既定のスキルのフォルダ（候補）と、登録済みかどうか", "The CLIs' default skill folders (candidates) and whether they are registered"))]
    Candidates {
        #[arg(help = tr!("プロジェクトID（プロジェクトの .claude/skills なども候補に出す）", "Project ID (also lists the project's .claude/skills and so on as candidates)"))]
        #[arg(long)]
        project: Option<String>,
    },
    #[command(about = tr!("フォルダを登録して読み込む（候補にないフォルダは「既存のフォルダ」として登録）", "Register a folder and load it (folders not among the candidates are registered as existing folders)"))]
    Add {
        path: PathBuf,
        #[arg(help = tr!("候補をプロジェクトの場所から探すときのプロジェクトID", "Project ID when looking for candidates in the project's locations"))]
        #[arg(long)]
        project: Option<String>,
    },
    #[command(about = tr!("登録を解除する（索引から外すだけ。ファイルは削除しない）", "Unregister (only removes it from the index; files aren't deleted)"))]
    Remove { id: String },
}

#[derive(Subcommand)]
enum SkillFileCmd {
    #[command(about = tr!("ファイルの内容（hash つき）。既定は SKILL.md", "File contents (with hash). Defaults to SKILL.md"))]
    Get {
        skill: String,
        #[arg(default_value = "SKILL.md")]
        path: String,
    },
    #[command(about = tr!("ファイルを保存する（「yokeで作成」は新しい版、「既存のフォルダ」は原本へ。「外部管理」は不可）。読み込んだときの hash が要る", "Save a file (a new revision for skills created in yoke, the original for existing folders; not for externally managed ones). Requires the hash from when you read it"))]
    Put {
        skill: String,
        #[arg(help = tr!("スキルのフォルダからの相対パス", "Path relative to the skill folder"))]
        path: String,
        #[arg(help = tr!("内容のファイル（- で標準入力）", "File with the contents (- for stdin)"))]
        #[arg(long)]
        from: PathBuf,
        #[arg(help = tr!("skill file get で表示された hash（新しいファイルなら省略）", "Hash shown by skill file get (omit for a new file)"))]
        #[arg(long)]
        expected_hash: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ToolKindArg {
    Script,
    Openapi,
    Other,
}

#[derive(Subcommand)]
enum ContextCmd {
    #[command(about = tr!("CLI が自分で読む指示ファイルと、見直しの候補（大きい・重複・見つからない取り込み・大きな節）", "Instruction files the CLI reads by itself and what to review (large, duplicates, missing imports, big sections)"))]
    Check {
        #[arg(long)]
        project: String,
        #[arg(help = tr!("エージェントの名前かID（その文脈の設定で見る）", "Agent name or ID (uses its context setting)"))]
        #[arg(long)]
        agent: Option<String>,
    },
    #[command(about = tr!("最近の会話の量（起動時・最大・圧縮の回数。最大の多い順）", "Recent conversation sizes (at start, peak, compactions; largest peak first)"))]
    Recent {
        #[arg(long, default_value_t = 30)]
        days: u32,
        #[arg(long, default_value_t = 10)]
        limit: u32,
    },
    #[command(about = tr!("見直しの候補を直す（--yes がなければ差分を見せるだけ）。元の中身は yoke のデータフォルダに残す", "Fix a finding (without --yes, only shows the diff). The original is kept in yoke's data folder"))]
    Fix {
        #[arg(help = tr!("context check の ID", "ID from context check"))]
        finding_id: String,
        #[arg(long)]
        project: String,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum BookmarkCmd {
    #[command(about = tr!("一覧（--task か --run のどちらかを指定）", "List (give --task or --run)"))]
    List {
        #[arg(help = tr!("このタスクの全会話のブックマーク", "Bookmarks across all of this task's conversations"))]
        #[arg(long, conflicts_with = "run", required_unless_present = "run")]
        task: Option<String>,
        #[arg(help = tr!("この run の会話のブックマーク", "Bookmarks in this run's conversation"))]
        #[arg(long)]
        run: Option<String>,
    },
    #[command(about = tr!("発言に印を付ける（項目の ID は session tail --json の items[].id）", "Bookmark a message (the item ID is items[].id from session tail --json)"))]
    Add {
        #[arg(long)]
        run: String,
        #[arg(long)]
        item: String,
    },
    #[command(about = tr!("印を外す", "Remove a bookmark"))]
    Remove { id: String },
}

#[derive(Subcommand)]
enum PlaybookCmd {
    List {
        #[arg(help = tr!("名前・使う場面・段で探す", "Search by name, use-when text, or steps"))]
        #[arg(long)]
        query: Option<String>,
        #[arg(help = tr!("アーカイブしたものも出す", "Include archived ones"))]
        #[arg(long)]
        archived: bool,
    },
    #[command(about = tr!("詳細（段と終わりの条件）。プレイブックはIDか名前で指す", "Details (steps and done-when conditions). Refer to playbooks by ID or name"))]
    Get { playbook: String },
}

#[derive(Subcommand)]
enum ToolCmd {
    List {
        #[arg(help = tr!("名前・用途・場所で探す", "Search by name, purpose, or path"))]
        #[arg(long)]
        query: Option<String>,
        #[arg(long, value_enum)]
        kind: Option<ToolKindArg>,
        #[arg(help = tr!("アーカイブしたものも出す", "Include archived ones"))]
        #[arg(long)]
        archived: bool,
    },
    #[command(about = tr!("詳細（OpenAPI はエンドポイントの一覧つき）。ツールはIDか名前で指す", "Details (OpenAPI definitions include their endpoints). Refer to tools by ID or name"))]
    Get { tool: String },
    #[command(about = tr!("ファイルを登録する（参照するだけ。種類は中身から決める）。登録済みなら変えない", "Register a file (reference only; the kind is decided from its contents). Already registered files are left as is"))]
    Register {
        file: PathBuf,
        #[arg(help = tr!("名前（省略時はファイル名）", "Name (defaults to the file name)"))]
        #[arg(long)]
        name: Option<String>,
        #[arg(help = tr!("いつ使うか", "When to use it"))]
        #[arg(long)]
        purpose: Option<String>,
        #[arg(help = tr!("呼び方（例：python3 deploy.py --env dev）。秘密の値は書かない", "How to call it (e.g. python3 deploy.py --env dev). Don't write secrets"))]
        #[arg(long)]
        usage: Option<String>,
    },
    #[command(about = tr!("変更する（指定した項目だけ）", "Change it (only the fields you specify)"))]
    #[command(group(clap::ArgGroup::new("change").required(true).multiple(true)))]
    Update {
        tool: String,
        #[arg(long, group = "change")]
        name: Option<String>,
        #[arg(help = tr!("いつ使うか", "When to use it"))]
        #[arg(long, group = "change")]
        purpose: Option<String>,
        #[arg(help = tr!("呼び方", "How to call it"))]
        #[arg(long, group = "change")]
        usage: Option<String>,
        #[arg(help = tr!("ファイルの場所を変える", "Change the file's location"))]
        #[arg(long, group = "change")]
        file: Option<PathBuf>,
    },
    #[command(about = tr!("アーカイブする（ファイルは変えない。restore で戻せる）", "Archive (the file isn't changed; undo with restore)"))]
    Archive { tool: String },
    #[command(about = tr!("アーカイブしたツールを戻す", "Restore an archived tool"))]
    Restore { tool: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum KnowledgeKind {
    Memory,
    Rule,
}

#[derive(Subcommand)]
enum KnowledgeCmd {
    List {
        #[arg(help = tr!("タイトル・タグで探す", "Search by title or tag"))]
        #[arg(long)]
        query: Option<String>,
        #[arg(long, value_enum)]
        kind: Option<KnowledgeKind>,
        #[arg(long)]
        project: Option<String>,
        #[arg(help = tr!("アーカイブ済みも含める", "Include archived ones"))]
        #[arg(long)]
        archived: bool,
    },
    Get {
        id: String,
    },
    #[command(about = tr!("Markdown ファイルを新しい知識として登録する（既定は個人の範囲）", "Register a Markdown file as new knowledge (personal scope by default)"))]
    Import {
        file: PathBuf,
        #[arg(help = tr!("タイトル（省略時は最初の見出しかファイル名）", "Title (defaults to the first heading or the file name)"))]
        #[arg(long)]
        title: Option<String>,
        #[arg(long, value_enum, default_value = "memory")]
        kind: KnowledgeKind,
        #[arg(help = tr!("プロジェクトの範囲にする", "Use the project scope"))]
        #[arg(long, conflicts_with = "task")]
        project: Option<String>,
        #[arg(help = tr!("タスクの範囲にする", "Use the task scope"))]
        #[arg(long)]
        task: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum CliKind {
    #[value(name = "claude_code")]
    ClaudeCode,
    Codex,
}

#[derive(Args)]
struct PlanArgs {
    #[arg(help = tr!("タスクID", "Task ID"))]
    #[arg(long)]
    task: Option<String>,
    #[arg(help = tr!("エージェントの名前かID", "Agent name or ID"))]
    #[arg(long)]
    agent: Option<String>,
    #[arg(help = tr!("CLI（エージェントを指定しないとき）", "CLI (when no agent is given)"))]
    #[arg(long, value_enum)]
    cli: Option<CliKind>,
    #[arg(help = tr!("作業フォルダ: project / repo:<名前> / worktree:<ID> / unit:<ID>（省略時は project）", "Working folder: project / repo:<name> / worktree:<ID> / unit:<ID> (defaults to project)"))]
    #[arg(long)]
    workspace: Option<String>,
    #[arg(help = tr!("タスクの目的を最初のメッセージとして渡す", "Pass the task's request as the first message"))]
    #[arg(long)]
    prompt: bool,
    #[arg(help = tr!("セッションの名前（省略時はエージェント名）", "Session name (defaults to the agent name)"))]
    #[arg(long)]
    name: Option<String>,
    #[arg(help = tr!("モデル（例: sonnet、opus。\"\" でCLIの既定。省略時はタスク・エージェント・設定の順。DEC-20261205-task-agent-model-mode）", "Model (e.g. sonnet, opus; \"\" for the CLI default. Defaults to the task's, then the agent's, then Settings. DEC-20261205-task-agent-model-mode)"))]
    #[arg(long)]
    model: Option<String>,
    #[arg(help = tr!("権限モード: default・acceptEdits・plan・auto（省略時はタスクの設定。Claude Code のみ）", "Permission mode: default, acceptEdits, plan, auto (defaults to the task's setting; Claude Code only)"))]
    #[arg(long)]
    mode: Option<String>,
    #[arg(help = tr!("推論の労力: low・medium・high・xhigh・max（省略時はタスクの設定。Claude Code のみ。DEC-20261218-reasoning-effort）", "Reasoning effort: low, medium, high, xhigh, max (defaults to the task's setting; Claude Code only. DEC-20261218-reasoning-effort)"))]
    #[arg(long)]
    effort: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum StopKind {
    Interrupt,
    Graceful,
    Force,
}

#[derive(Clone, Copy, ValueEnum)]
enum Until {
    #[value(name = "response_finished")]
    ResponseFinished,
    Exited,
}

#[derive(Subcommand)]
enum SessionCmd {
    #[command(about = tr!("一覧（稼働中が先）", "List (running ones first)"))]
    List {
        #[arg(help = tr!("稼働中だけ", "Only running ones"))]
        #[arg(long)]
        live: bool,
        #[arg(help = tr!("エージェントの名前かID（そのエージェントで起動したもの）", "Agent name or ID (sessions launched with that agent)"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
    },
    Get {
        session_id: String,
    },
    #[command(about = tr!("起動のプレビュー（起動しない）。表示された計画IDで launch する", "Preview a launch (doesn't launch). Use the plan ID shown with launch"))]
    Plan(PlanArgs),
    #[command(about = tr!("起動する（--plan <計画ID>、または plan と同じ指定に --yes で1回に）", "Launch (--plan <plan ID>, or the same options as plan with --yes)"))]
    Launch {
        #[arg(help = tr!("計画ID（session plan の結果）", "Plan ID (from session plan)"))]
        #[arg(long, conflicts_with_all = ["task", "agent", "cli", "workspace", "prompt", "name"])]
        plan: Option<String>,
        #[command(flatten)]
        spec: PlanArgs,
        #[arg(help = tr!("プレビューを確認せずに起動する", "Launch without reviewing the preview"))]
        #[arg(long)]
        yes: bool,
    },
    #[command(about = tr!("Claude Code のセッションを前回の作業フォルダで再開する", "Resume a Claude Code session in its last working folder"))]
    Resume {
        #[arg(required_unless_present = "interrupted")]
        session_id: Option<String>,
        #[arg(help = tr!("途切れたセッション（session interrupted の、再開できるものすべて）", "Interrupted sessions (every resumable one in session interrupted)"))]
        #[arg(long, conflicts_with = "session_id")]
        interrupted: bool,
    },
    #[command(about = tr!("途切れたセッション（yoke の終了・クラッシュで止まり、まだ再開していないもの）", "Interrupted sessions (stopped when yoke quit or crashed, not resumed yet)"))]
    Interrupted,
    #[command(about = tr!("文脈の振り返り：起動時・最大・圧縮の回数、読まれた指示ファイル、大きかったツールの出力", "Context review: at start, peak, compactions, instruction files read, and the largest tool outputs"))]
    Context {
        run_id: String,
    },
    #[command(about = tr!("コンテキストの分析：今の量の内訳、依頼ごとの増え方、キャッシュ、圧縮、繰り返し読んだもの、サブエージェント（会話ログから）", "Context analysis: what fills it now, growth per request, cache, compactions, repeated reads, subagents (from the conversation log)"))]
    Analyze {
        run_id: String,
    },
    #[command(about = tr!("新しいセッションで続ける：引き継ぎメモを最初のメッセージにして、同じ作業フォルダで起動する。--cli でCLIを切り替えられる。--yes がなければメモと計画を見せるだけ", "Continue in a new session in the same working folder with a handoff note as the first message. Use --cli to switch CLIs. Without --yes, only shows the note and the plan"))]
    Continue {
        run_id: String,
        #[arg(help = tr!("引き継ぎ先のCLI（省略時は元と同じ）", "CLI to continue with (defaults to the original CLI)"))]
        #[arg(long, value_enum)]
        cli: Option<CliKind>,
        #[arg(help = tr!("引き継ぎメモの代わりに送る文（- で標準入力）", "Text to send instead of the handoff note (- for stdin)"))]
        #[arg(long)]
        message: Option<String>,
        #[arg(help = tr!("元のセッションを止めない", "Don't stop the original session"))]
        #[arg(long)]
        keep: bool,
        #[arg(help = tr!("確認せずに起動する", "Launch without reviewing"))]
        #[arg(long)]
        yes: bool,
    },
    Rename {
        session_id: String,
        name: String,
    },
    #[command(about = tr!("依頼を送る（貼り付け＋Enter）。応答終了の Claude Code にだけ送れる（承認待ち・入力待ちには送らない）", "Send a request (paste + Enter). Only to Claude Code sessions whose response has finished (not while waiting for approval or input)"))]
    Send {
        run_id: String,
        #[arg(help = tr!("依頼（- で標準入力）", "Request (- for stdin)"))]
        text: String,
        #[arg(help = tr!("次の応答終了まで待つ", "Wait for the next finished response"))]
        #[arg(long)]
        wait: bool,
        #[arg(help = tr!("待つ上限（秒）", "Maximum wait (seconds)"))]
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    Stop {
        run_id: String,
        #[arg(long, value_enum, default_value = "graceful")]
        mode: StopKind,
    },
    #[command(about = tr!("状態になるまで待つ（すでにその状態ならすぐ返る）", "Wait for a state (returns at once if already in it)"))]
    Wait {
        run_id: String,
        #[arg(long, value_enum, default_value = "response_finished")]
        until: Until,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    #[command(about = tr!("会話ログの直近の発言（端末の生出力は返さない）", "Latest messages in the conversation log (raw terminal output isn't returned)"))]
    Tail {
        run_id: String,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum AttentionCmd {
    List,
}

#[derive(Subcommand)]
enum UsageCmd {
    Summary {
        #[arg(help = tr!("開始日（YYYY-MM-DD。省略時は今日）", "Start date (YYYY-MM-DD; defaults to today)"))]
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        project: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Arrange {
    Tab,
    Auto,
    Row,
    Col,
}

#[derive(Subcommand)]
enum WorkspaceCmd {
    #[command(about = tr!("セッションをワークスペースで開く", "Open a session in the workspace"))]
    Open { run_id: String },
    #[command(about = tr!("タブの並べ方", "How tabs are arranged"))]
    Arrange {
        #[arg(value_enum)]
        arrange: Arrange,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ScreenName {
    Dashboard,
    Workspace,
    Projects,
    Project,
    Task,
    Session,
    Usage,
    Rules,
    Memory,
    Skills,
    Tools,
    Playbooks,
    Agents,
    Automations,
    Settings,
}

#[derive(Clone, Copy, ValueEnum)]
enum ProjectTab {
    Tasks,
    Issues,
    Files,
    #[value(help = tr!("エディタのタブ（開くだけ。エディタは起動しない）", "The Editor tab (opens it only; doesn't start the editor)"))]
    Editor,
    Worktrees,
    Units,
    #[value(help = tr!("文脈のタブ（指示ファイルの大きさと見直し）", "The Context tab (instruction file sizes and what to review)"))]
    Context,
    Settings,
}

// 開く場所
#[derive(Clone, Copy, ValueEnum)]
enum Where {
    #[value(help = tr!("表示中ならそこへ移る", "Go there if it is already shown"))]
    Auto,
    Tab,
    #[value(help = tr!("右に分割", "Split right"))]
    Row,
    #[value(help = tr!("下に分割", "Split down"))]
    Col,
}

fn value_name<T: ValueEnum>(v: T) -> String {
    v.to_possible_value()
        .map(|p| p.get_name().to_string())
        .unwrap_or_default()
}

#[derive(Subcommand)]
enum ScreenCmd {
    #[command(about = tr!("今の画面（表示中の画面・タブとペイン・開いているダイアログ）", "The current screen (what is shown, tabs and panes, open dialog)"))]
    Show,
    #[command(about = tr!("画面を開く（project・task・session は対象のID。rules・memory・skills・tools・agents・automations は省略できる）", "Open a screen (project, task, and session need a target ID; optional for rules, memory, skills, tools, agents, and automations)"))]
    Open {
        #[arg(value_enum)]
        screen: ScreenName,
        id: Option<String>,
        #[arg(help = tr!("プロジェクトのタブ", "Project tab"))]
        #[arg(long, value_enum)]
        tab: Option<ProjectTab>,
        #[arg(help = tr!("task・session をワークスペースのどこに開くか", "Where in the workspace to open a task or session"))]
        #[arg(long = "in", value_enum, default_value = "auto")]
        place: Where,
    },
    #[command(about = tr!("ファイルを表示する（読み取り専用。Markdown・CSV・PDF・画像・HTML・文字のファイル）", "Show a file (read only: Markdown, CSV, PDF, images, HTML, and text files)"))]
    File {
        #[arg(help = tr!("run:<ID> / project:<ID> / unit:<ID> / worktree:<ID> / repo:<プロジェクトID>/<名前>", "run:<ID> / project:<ID> / unit:<ID> / worktree:<ID> / repo:<projectID>/<name>"))]
        target: String,
        #[arg(help = tr!("作業フォルダからの相対パス", "Path relative to the working folder"))]
        path: String,
    },
    #[command(about = tr!("変更レビュー（差分）を開く", "Open the changes view (diff)"))]
    Changes {
        /// run:<ID> / project:<ID> / unit:<ID> / worktree:<ID>
        target: String,
        #[arg(long = "in", value_enum, default_value = "auto")]
        place: Where,
    },
    #[command(about = tr!("プロジェクトの「課題」で課題を開く", "Open an issue under the project's Issues"))]
    Issue {
        #[arg(long)]
        project: String,
        key: String,
    },
    #[command(about = tr!("「新しい作業」に値を入れて開く（作成は人が押す）", "Open New work with values filled in (a person presses create)"))]
    NewWork {
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, conflicts_with = "objective_file")]
        objective: Option<String>,
        #[arg(help = tr!("依頼文のファイル（- で標準入力）", "File with the request (- for stdin)"))]
        #[arg(long)]
        objective_file: Option<PathBuf>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        base: Option<String>,
        #[arg(long)]
        repo: Vec<String>,
        #[arg(long)]
        issue: Vec<String>,
    },
    #[command(about = tr!("起動ダイアログを開く（起動は人が押す）", "Open the launch dialog (a person presses start)"))]
    Launch {
        #[arg(long)]
        task: String,
        #[arg(help = tr!("エージェントの名前かID", "Agent name or ID"))]
        #[arg(long)]
        agent: Option<String>,
        #[arg(help = tr!("作業フォルダ: project / repo:<名前> / worktree:<ID> / unit:<ID>", "Working folder: project / repo:<name> / worktree:<ID> / unit:<ID>"))]
        #[arg(long)]
        workspace: Option<String>,
    },
    #[command(about = tr!("ペインへ移る（IDは screen show の結果）", "Move to a pane (ID from screen show)"))]
    Focus { pane_id: String },
    #[command(about = tr!("ペインを最大化する（--off で戻す）", "Maximize a pane (--off to restore)"))]
    Zoom {
        pane_id: String,
        #[arg(long)]
        off: bool,
    },
    #[command(about = tr!("ペインを閉じる（セッションは停止しない。シェル・エディタ・未保存のペインは閉じない）", "Close a pane (doesn't stop the session; shell, editor, and unsaved panes aren't closed)"))]
    Close { pane_id: String },
}

enum Fail {
    Local(String),
    Call(CallError),
}

impl From<CallError> for Fail {
    fn from(e: CallError) -> Self {
        Fail::Call(e)
    }
}

type Printer = fn(&Value);

fn call(method: &str, params: Value) -> Result<Value, Fail> {
    Ok(client::call(method, params, CALL_TIMEOUT)?)
}

fn read_text(path: &Path) -> Result<String, Fail> {
    if path == Path::new("-") {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| {
            Fail::Local(trf!(
                "標準入力を読めませんでした: {e}",
                "Couldn't read stdin: {e}"
            ))
        })?;
        return Ok(s);
    }
    std::fs::read_to_string(path).map_err(|e| {
        Fail::Local(trf!(
            "{} を読めませんでした: {e}",
            "Couldn't read {}: {e}",
            path.display()
        ))
    })
}

fn objective(text: Option<String>, file: Option<PathBuf>) -> Result<Option<String>, Fail> {
    match (text, file) {
        (Some(t), _) => Ok(Some(t)),
        (None, Some(f)) => read_text(&f).map(Some),
        _ => Ok(None),
    }
}

fn workspace(spec: &str) -> Result<Value, Fail> {
    match spec.split_once(':') {
        None if spec == "project" => Ok(json!({ "kind": "project" })),
        Some(("repo", name)) if !name.is_empty() => Ok(json!({ "kind": "repo", "repo": name })),
        Some((kind @ ("worktree" | "unit"), id)) if !id.is_empty() => {
            Ok(json!({ "kind": kind, "id": id }))
        }
        _ => Err(Fail::Local(trf!(
            "--workspace は project・repo:<名前>・worktree:<ID>・unit:<ID> のどれかです（{spec}）",
            "--workspace must be project, repo:<name>, worktree:<ID>, or unit:<ID> ({spec})"
        ))),
    }
}

fn plan_params(a: &PlanArgs) -> Result<Value, Fail> {
    let task = a.task.as_deref().ok_or_else(|| {
        Fail::Local(
            tr!(
                "--task（タスクID）を指定してください",
                "Specify --task (task ID)"
            )
            .into(),
        )
    })?;
    let mut p = json!({ "taskId": task, "initialPrompt": a.prompt });
    if let Some(agent) = &a.agent {
        p["agent"] = json!(agent);
    }
    if let Some(c) = a.cli {
        p["adapter"] = json!(cli_name(c));
    }
    if let Some(w) = &a.workspace {
        p["workspace"] = workspace(w)?;
    }
    if let Some(n) = &a.name {
        p["sessionName"] = json!(n);
    }
    if let Some(m) = &a.model {
        p["model"] = json!(m);
    }
    if let Some(m) = &a.mode {
        p["permissionMode"] = json!(m);
    }
    if let Some(e) = &a.effort {
        p["effort"] = json!(e);
    }
    Ok(p)
}

// 知識のタイトル：最初の見出し、なければファイル名。
fn knowledge_title(body: &str, file: &Path) -> String {
    body.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("# ").map(str::trim))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            file.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| tr!("無題", "Untitled").into())
        })
}

fn execute(cmd: Cmd) -> Result<(Value, Printer), Fail> {
    Ok(match cmd {
        Cmd::Status => (call("status", json!({}))?, print_status),
        Cmd::Agent(c) => match c {
            AgentCmd::List { archived } => (
                call("agent_list", json!({ "includeArchived": archived }))?,
                print_agents,
            ),
            AgentCmd::Get { agent } => (call("agent_get", json!({ "name": agent }))?, print_agent),
            AgentCmd::Usage { agent } => (
                call("agent_usage", json!({ "name": agent }))?,
                print_agent_usage,
            ),
            AgentCmd::Import { file, new } => {
                let content = read_text(&file)?;
                (
                    call("agent_import", json!({ "content": content, "new": new }))?,
                    print_imported,
                )
            }
            AgentCmd::Export {
                agent,
                output,
                force,
            } => {
                let mut v = call("agent_export", json!({ "name": agent }))?;
                if let Some(path) = output {
                    if path.exists() && !force {
                        return Err(Fail::Local(trf!(
                            "{} が既にあります（上書きするには --force）",
                            "{} already exists (--force to overwrite)",
                            path.display()
                        )));
                    }
                    std::fs::write(&path, v["content"].as_str().unwrap_or("")).map_err(|e| {
                        Fail::Local(trf!(
                            "{} に書き出せませんでした: {e}",
                            "Couldn't write to {}: {e}",
                            path.display()
                        ))
                    })?;
                    v["writtenTo"] = json!(path.to_string_lossy());
                }
                (v, print_exported)
            }
            AgentCmd::Archive { agent } => (
                call("agent_archive", json!({ "name": agent }))?,
                print_archived,
            ),
            AgentCmd::Restore { agent } => (
                call("agent_restore", json!({ "name": agent }))?,
                print_restored,
            ),
        },
        Cmd::Project(c) => match c {
            ProjectCmd::List => (call("project_list", json!({}))?, print_projects),
            ProjectCmd::Get { id } => (call("project_get", json!({ "id": id }))?, print_pretty),
            ProjectCmd::Places { id } => {
                (call("project_places", json!({ "id": id }))?, print_pretty)
            }
            ProjectCmd::Inspect { folder } => (
                call("project_inspect", json!({ "path": abs_folder(&folder)? }))?,
                print_project_inspect,
            ),
            ProjectCmd::Add { folder, name, repo } => (
                call(
                    "project_add",
                    json!({ "path": abs_folder(&folder)?, "name": name, "repos": repo }),
                )?,
                print_project_added,
            ),
            ProjectCmd::Update {
                id,
                name,
                agent,
                expected_revision,
            } => (
                call(
                    "project_update",
                    json!({ "id": id, "name": name, "agent": agent, "expectedRevision": expected_revision }),
                )?,
                print_project_saved,
            ),
            ProjectCmd::AddRepo { id, folder, repo } => (
                call(
                    "project_add_repos",
                    json!({ "id": id, "path": abs_folder(&folder)?, "repos": repo }),
                )?,
                print_project_saved,
            ),
        },
        Cmd::Task(c) => match c {
            TaskCmd::List {
                project,
                archived,
                all,
                awaiting,
            } => {
                let mut f = json!({});
                if let Some(p) = project {
                    f["projectId"] = json!(p);
                }
                if archived {
                    f["archived"] = json!(true);
                } else if all {
                    f["archived"] = json!("all");
                }
                if awaiting {
                    f["awaiting"] = json!(true);
                }
                (call("task_list", f)?, print_tasks)
            }
            TaskCmd::Get { id } => (call("task_get", json!({ "id": id }))?, print_task),
            TaskCmd::Create {
                project,
                title,
                objective: o,
                objective_file,
            } => {
                let o = objective(o, objective_file)?.unwrap_or_default();
                (
                    call(
                        "task_create",
                        json!({ "projectId": project, "title": title, "objective": o }),
                    )?,
                    print_task_saved,
                )
            }
            TaskCmd::Update {
                id,
                expected_revision,
                title,
                objective: o,
                objective_file,
                agent,
                model,
                mode,
                effort,
            } => {
                let mut patch = json!({});
                if let Some(t) = title {
                    patch["title"] = json!(t);
                }
                if let Some(o) = objective(o, objective_file)? {
                    patch["objective"] = json!(o);
                }
                // 起動の設定は指定した項目だけ変える（yoke 側で今の値と合わせる）
                let mut launch = json!({});
                if let Some(a) = agent {
                    launch["agent"] = json!(a);
                }
                if let Some(m) = model {
                    launch["model"] = json!(m);
                }
                if let Some(m) = mode {
                    launch["permissionMode"] = json!(m);
                }
                if let Some(x) = effort {
                    launch["effort"] = json!(x);
                }
                if launch.as_object().is_some_and(|m| !m.is_empty()) {
                    patch["launch"] = launch;
                }
                if patch.as_object().is_some_and(|m| m.is_empty()) {
                    return Err(Fail::Local(
                        tr!(
                            "変更する項目（--title・--objective・--agent・--model・--mode・--effort）を指定してください",
                            "Specify what to change (--title, --objective, --agent, --model, --mode, --effort)"
                        )
                        .into(),
                    ));
                }
                (
                    call(
                        "task_update",
                        json!({ "id": id, "expectedRevision": expected_revision, "patch": patch }),
                    )?,
                    print_task_saved,
                )
            }
            TaskCmd::Archive { id } => {
                (call("task_archive", json!({ "id": id }))?, print_task_saved)
            }
            TaskCmd::Favorite { id, off } => (
                call("task_set_favorite", json!({ "id": id, "on": !off }))?,
                print_task_saved,
            ),
        },
        Cmd::Knowledge(c) => match c {
            KnowledgeCmd::List {
                query,
                kind,
                project,
                archived,
            } => {
                let mut f = json!({ "includeArchived": archived });
                if let Some(q) = query {
                    f["q"] = json!(q);
                }
                if let Some(k) = kind {
                    f["kind"] = json!(knowledge_kind(k));
                }
                if let Some(p) = project {
                    f["scopeKind"] = json!("project");
                    f["scopeId"] = json!(p);
                }
                (call("knowledge_list", f)?, print_knowledge_list)
            }
            KnowledgeCmd::Get { id } => {
                (call("knowledge_get", json!({ "id": id }))?, print_knowledge)
            }
            KnowledgeCmd::Import {
                file,
                title,
                kind,
                project,
                task,
            } => {
                let body = read_text(&file)?;
                let title = title.unwrap_or_else(|| knowledge_title(&body, &file));
                let (scope, scope_id) = match (project, task) {
                    (Some(p), _) => ("project", Some(p)),
                    (None, Some(t)) => ("task", Some(t)),
                    _ => ("personal", None),
                };
                (
                    call(
                        "knowledge_import",
                        json!({ "title": title, "body": body, "kind": knowledge_kind(kind), "scopeKind": scope, "scopeId": scope_id }),
                    )?,
                    print_knowledge_saved,
                )
            }
        },
        Cmd::Session(c) => match c {
            SessionCmd::List {
                live,
                agent,
                task,
                project,
                limit,
            } => {
                let mut f = json!({ "liveOnly": live });
                if let Some(a) = agent {
                    f["agent"] = json!(a);
                }
                if let Some(t) = task {
                    f["taskId"] = json!(t);
                }
                if let Some(p) = project {
                    f["projectId"] = json!(p);
                }
                if let Some(l) = limit {
                    f["limit"] = json!(l);
                }
                (call("session_list", f)?, print_sessions)
            }
            SessionCmd::Get { session_id } => (
                call("session_get", json!({ "sessionId": session_id }))?,
                print_session,
            ),
            SessionCmd::Plan(a) => (call("session_plan", plan_params(&a)?)?, print_plan),
            SessionCmd::Launch { plan, spec, yes } => {
                let plan_id = match plan {
                    Some(p) => p,
                    None if yes => {
                        let preview = call("session_plan", plan_params(&spec)?)?;
                        preview["planId"]
                            .as_str()
                            .ok_or_else(|| {
                                Fail::Local(
                                    tr!("計画IDを取得できませんでした", "Couldn't get the plan ID")
                                        .into(),
                                )
                            })?
                            .to_string()
                    }
                    None => {
                        return Err(Fail::Local(
                            tr!("--plan <計画ID> を指定するか、plan と同じ指定に --yes を付けてください（先に yoke-cli session plan で内容を確認できます）", "Specify --plan <plan ID>, or add --yes to the same options as plan (review first with yoke-cli session plan)").into(),
                        ));
                    }
                };
                (
                    call("session_launch", json!({ "planId": plan_id }))?,
                    print_launched,
                )
            }
            SessionCmd::Resume {
                session_id: Some(session_id),
                ..
            } => (
                call("session_resume", json!({ "sessionId": session_id }))?,
                print_launched,
            ),
            SessionCmd::Resume {
                session_id: None, ..
            } => (
                call("session_resume_interrupted", json!({}))?,
                print_resumed,
            ),
            SessionCmd::Interrupted => (call("session_interrupted", json!({}))?, print_interrupted),
            SessionCmd::Context { run_id } => (
                call("session_context", json!({ "runId": run_id }))?,
                print_session_context,
            ),
            SessionCmd::Analyze { run_id } => (
                call("session_context_analysis", json!({ "runId": run_id }))?,
                print_context_analysis,
            ),
            SessionCmd::Continue {
                run_id,
                cli,
                message,
                keep,
                yes,
            } => {
                let draft = call("session_handoff_draft", json!({ "runId": run_id }))?;
                let text = match message.as_deref() {
                    Some("-") => read_text(Path::new("-"))?,
                    Some(t) => t.to_string(),
                    None => draft["text"].as_str().unwrap_or("").to_string(),
                };
                let adapter = cli
                    .map(cli_name)
                    .unwrap_or_else(|| draft["adapter"].as_str().unwrap_or("claude_code"));
                let mut req = json!({
                    "taskId": draft["taskId"], "adapter": adapter, "firstMessage": text,
                    "profileId": if draft["adapter"] == adapter { draft["profileId"].clone() } else { Value::Null },
                    "sessionName": draft["sessionName"],
                });
                if draft["workspace"].is_object() {
                    req["workspace"] = draft["workspace"].clone();
                }
                let preview = call("session_plan", req)?;
                if preview["initialPrompt"]["send"] != json!(true) {
                    return Err(Fail::Local(
                        tr!(
                            "引き継ぎメモを送れないため、起動しませんでした",
                            "Didn't launch because the handoff note can't be sent"
                        )
                        .into(),
                    ));
                }
                if !yes {
                    (
                        json!({ "handoff": text, "plan": preview }),
                        print_continue_plan,
                    )
                } else {
                    let mut launched =
                        call("session_launch", json!({ "planId": preview["planId"] }))?;
                    let stop = !keep && draft["live"] == json!(true);
                    if stop {
                        call(
                            "session_stop",
                            json!({ "runId": run_id, "mode": "graceful" }),
                        )?;
                    }
                    launched["stoppedRunId"] = if stop { json!(run_id) } else { Value::Null };
                    (launched, print_continued)
                }
            }
            SessionCmd::Rename { session_id, name } => (
                call(
                    "session_rename",
                    json!({ "sessionId": session_id, "name": name }),
                )?,
                print_renamed,
            ),
            SessionCmd::Send {
                run_id,
                text,
                wait,
                timeout,
            } => {
                let text = if text == "-" {
                    read_text(Path::new("-"))?
                } else {
                    text
                };
                let mut p = json!({ "runId": run_id, "text": text });
                let mut limit = CALL_TIMEOUT;
                if wait {
                    p["wait"] = json!({ "until": "response_finished", "timeoutSec": timeout });
                    limit += Duration::from_secs(timeout);
                }
                (client::call("session_send", p, limit)?, print_sent)
            }
            SessionCmd::Stop { run_id, mode } => {
                let mode = match mode {
                    StopKind::Interrupt => "interrupt",
                    StopKind::Graceful => "graceful",
                    StopKind::Force => "force",
                };
                (
                    call("session_stop", json!({ "runId": run_id, "mode": mode }))?,
                    print_stopped,
                )
            }
            SessionCmd::Wait {
                run_id,
                until,
                timeout,
            } => {
                let until = match until {
                    Until::ResponseFinished => "response_finished",
                    Until::Exited => "exited",
                };
                (
                    client::call(
                        "session_wait",
                        json!({ "runId": run_id, "until": until, "timeoutSec": timeout }),
                        Duration::from_secs(timeout + 60),
                    )?,
                    print_waited,
                )
            }
            SessionCmd::Tail { run_id, limit } => (
                call("session_tail", json!({ "runId": run_id, "limit": limit }))?,
                print_tail,
            ),
        },
        Cmd::Attention(AttentionCmd::List) => (call("attention_list", json!({}))?, print_attention),
        Cmd::Skill(c) => skill_cmd(c)?,
        Cmd::Tool(c) => tool_cmd(c)?,
        Cmd::Playbook(c) => playbook_cmd(c)?,
        Cmd::Bookmark(c) => bookmark_cmd(c)?,
        Cmd::Context(ContextCmd::Recent { days, limit }) => (
            call("context_recent", json!({ "days": days, "limit": limit }))?,
            print_context_recent,
        ),
        Cmd::Context(ContextCmd::Check { project, agent }) => (
            call(
                "context_check",
                json!({ "projectId": project, "agent": agent }),
            )?,
            print_context_check,
        ),
        Cmd::Context(ContextCmd::Fix {
            finding_id,
            project,
            agent,
            yes,
        }) => {
            let plan = call(
                "context_fix_plan",
                json!({ "projectId": project, "agent": agent, "findingId": finding_id }),
            )?;
            if yes {
                (
                    call("context_fix_apply", json!({ "planId": plan["planId"] }))?,
                    print_context_fixed,
                )
            } else {
                (plan, print_context_fix_plan)
            }
        }
        Cmd::Settings(SettingsCmd::DefaultModel { cli, model }) => match model {
            None => (call("default_model_get", json!({}))?, print_default_models),
            Some(m) => (
                call(
                    "default_model_set",
                    json!({ "adapter": cli_name(cli.unwrap_or(CliKind::ClaudeCode)), "model": m }),
                )?,
                print_default_models,
            ),
        },
        Cmd::Usage(UsageCmd::Summary { from, to, project }) => (
            call(
                "usage_summary",
                json!({ "from": from, "to": to, "projectId": project }),
            )?,
            print_usage,
        ),
        Cmd::Issue(c) => match c {
            IssueCmd::Sources { project } => (
                call("issue_sources", json!({ "projectId": project }))?,
                print_pretty,
            ),
            IssueCmd::List {
                project,
                source,
                repo,
                pr,
                backlog_project,
                state,
                mine,
                query,
            } => {
                let mut p = json!({
                    "projectId": project,
                    "source": match source { IssueSource::Github => "github", IssueSource::Backlog => "backlog" },
                    "pr": pr, "mine": mine,
                });
                if let Some(r) = repo {
                    p["repo"] = json!(r);
                }
                if let Some(b) = backlog_project {
                    p["project"] = json!(b);
                }
                if let Some(st) = state {
                    p["state"] = json!(match st {
                        IssueState::Open => "open",
                        IssueState::Closed => "closed",
                        IssueState::All => "all",
                    });
                }
                if let Some(q) = query {
                    p["query"] = json!(q);
                }
                (call("issue_list", p)?, print_issues)
            }
            IssueCmd::Get { project, key } => (
                call("issue_get", json!({ "projectId": project, "key": key }))?,
                print_issue,
            ),
        },
        Cmd::Propose(c) => {
            let (method, params, wait, timeout) = match c {
                ProposeCmd::Work {
                    project,
                    title,
                    branch,
                    at,
                    no_changes,
                    base,
                    repos,
                    objective: o,
                    objective_file,
                    agent,
                    issues,
                    no_launch,
                    reason,
                    wait,
                    timeout,
                } => (
                    "work_propose",
                    json!({
                        "projectId": project, "title": title, "branch": branch, "base": base, "repos": repos,
                        "at": at, "showChanges": !no_changes,
                        "objective": objective(o, objective_file)?.unwrap_or_default(), "agent": agent,
                        "issues": issues, "launch": !no_launch, "reason": reason,
                    }),
                    wait,
                    timeout,
                ),
                ProposeCmd::Launch {
                    task,
                    agent,
                    workspace: w,
                    prompt,
                    reason,
                    wait,
                    timeout,
                } => {
                    let mut p = json!({ "taskId": task, "agent": agent, "prompt": prompt, "reason": reason });
                    if let Some(w) = w {
                        p["workspace"] = workspace(&w)?;
                    }
                    ("launch_propose", p, wait, timeout)
                }
                ProposeCmd::Memory {
                    project,
                    title,
                    body,
                    body_file,
                    run,
                    reason,
                    wait,
                    timeout,
                } => (
                    "memory_propose",
                    json!({
                        "projectId": project, "title": title, "runId": run, "reason": reason,
                        "body": objective(body, body_file)?.unwrap_or_default(),
                    }),
                    wait,
                    timeout,
                ),
            };
            let v = call(method, params)?;
            if !wait {
                (v, print_proposal)
            } else {
                let id = v["id"].as_str().unwrap_or("").to_string();
                (wait_proposal(&id, timeout)?, print_proposal)
            }
        }
        Cmd::Proposal(c) => match c {
            ProposalCmd::List {
                status,
                mine,
                limit,
            } => {
                let st = match status {
                    ProposalStatus::Pending => "pending",
                    ProposalStatus::Applied => "applied",
                    ProposalStatus::Rejected => "rejected",
                    ProposalStatus::HandedOff => "handed_off",
                    ProposalStatus::Failed => "failed",
                    ProposalStatus::Expired => "expired",
                    ProposalStatus::All => "all",
                };
                (
                    call(
                        "proposal_list",
                        json!({ "status": st, "mine": mine, "limit": limit }),
                    )?,
                    print_proposals,
                )
            }
            ProposalCmd::Get { id } => (call("proposal_get", json!({ "id": id }))?, print_proposal),
            ProposalCmd::Wait { id, timeout } => (wait_proposal(&id, timeout)?, print_proposal),
        },
        Cmd::Screen(c) => screen(c)?,
        Cmd::Shell(ShellCmd::List) => (call("shell_list", json!({}))?, print_shells),
        Cmd::Shell(ShellCmd::Open { target, place }) => (
            call(
                "shell_open",
                json!({ "target": target, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        Cmd::Editor(EditorCmd::Open {
            target,
            path,
            line,
            place,
        }) => (
            call(
                "editor_open",
                json!({ "target": target, "path": path, "line": line, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        Cmd::App(AppCmd::List) => (call("app_list", json!({}))?, print_apps),
        Cmd::App(AppCmd::Open {
            target,
            path,
            app,
            kind,
        }) => (
            call(
                "app_open",
                json!({ "target": target, "path": path, "app": app, "kind": kind.map(value_name) }),
            )?,
            print_app_opened,
        ),
        Cmd::Git(c) => git(c)?,
        Cmd::MainTest(c) => (
            match c {
                MainTestCmd::Status { target, repo } => call(
                    "main_test_status",
                    json!({ "target": target, "repo": repo }),
                )?,
                MainTestCmd::Start { target, repo } => {
                    call("main_test_start", json!({ "target": target, "repo": repo }))?
                }
                MainTestCmd::End {
                    target,
                    repo,
                    forget,
                } => call(
                    "main_test_end",
                    json!({ "target": target, "repo": repo, "forget": forget }),
                )?,
            },
            print_main_test,
        ),
        Cmd::Unit(UnitCmd::List { project }) => (
            call("unit_list", json!({ "projectId": project }))?,
            print_units,
        ),
        Cmd::Unit(UnitCmd::Get { id }) => (call("unit_get", json!({ "id": id }))?, print_pretty),
        Cmd::Worktree(WorktreeCmd::List { project }) => (
            call("worktree_list", json!({ "projectId": project }))?,
            print_worktrees,
        ),
        Cmd::Workspace(c) => match c {
            WorkspaceCmd::Open { run_id } => (
                call("workspace_open", json!({ "runId": run_id }))?,
                print_opened,
            ),
            WorkspaceCmd::Arrange { arrange } => {
                let a = match arrange {
                    Arrange::Tab => "tab",
                    Arrange::Auto => "auto",
                    Arrange::Row => "row",
                    Arrange::Col => "col",
                };
                (
                    call("workspace_arrange", json!({ "arrange": a }))?,
                    print_arranged,
                )
            }
        },
    })
}

fn git(c: GitCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        GitCmd::Status { target, repo } => (
            call("git_state", json!({ "target": target, "repo": repo }))?,
            print_pretty,
        ),
        GitCmd::Changes { target } => (
            call("git_changes", json!({ "target": target }))?,
            print_changes,
        ),
        GitCmd::Diff {
            target,
            path,
            repo,
            kind,
        } => (
            call(
                "git_diff",
                json!({ "target": target, "path": path, "repo": repo, "kind": kind.map(value_name) }),
            )?,
            print_git_diff,
        ),
        GitCmd::Log {
            target,
            repo,
            limit,
        } => (
            call(
                "git_log",
                json!({ "target": target, "repo": repo, "limit": limit }),
            )?,
            print_pretty,
        ),
        GitCmd::Branches { target, repo } => (
            call("git_branches", json!({ "target": target, "repo": repo }))?,
            print_pretty,
        ),
    })
}

fn screen(c: ScreenCmd) -> Result<(Value, Printer), Fail> {
    let pane = |pane_id: String, op: &str| {
        call("screen_pane", json!({ "paneId": pane_id, "op": op }))
            .map(|v| (v, print_screen_done as Printer))
    };
    Ok(match c {
        ScreenCmd::Show => (call("screen_get", json!({}))?, print_screen),
        ScreenCmd::Open {
            screen,
            id,
            tab,
            place,
        } => (
            call(
                "screen_open",
                json!({ "screen": value_name(screen), "id": id, "tab": tab.map(value_name), "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::File { target, path } => (
            call("screen_file", json!({ "target": target, "path": path }))?,
            print_screen_done,
        ),
        ScreenCmd::Changes { target, place } => (
            call(
                "screen_changes",
                json!({ "target": target, "where": value_name(place) }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::Issue { project, key } => (
            call("screen_issue", json!({ "projectId": project, "key": key }))?,
            print_screen_done,
        ),
        ScreenCmd::NewWork {
            project,
            title,
            objective: text,
            objective_file,
            branch,
            base,
            repo,
            issue,
        } => (
            call(
                "screen_new_work",
                json!({
                    "projectId": project, "title": title, "objective": objective(text, objective_file)?,
                    "branch": branch, "base": base, "repos": repo, "issues": issue,
                }),
            )?,
            print_screen_done,
        ),
        ScreenCmd::Launch {
            task,
            agent,
            workspace: ws,
        } => {
            let mut p = json!({ "taskId": task, "agent": agent });
            if let Some(w) = ws {
                p["workspace"] = workspace(&w)?;
            }
            (call("screen_launch", p)?, print_screen_done)
        }
        ScreenCmd::Focus { pane_id } => pane(pane_id, "focus")?,
        ScreenCmd::Zoom { pane_id, off } => pane(pane_id, if off { "unzoom" } else { "zoom" })?,
        ScreenCmd::Close { pane_id } => pane(pane_id, "close")?,
    })
}

fn cli_name(k: CliKind) -> &'static str {
    match k {
        CliKind::ClaudeCode => "claude_code",
        CliKind::Codex => "codex",
    }
}

// 引用符で囲んだ「~/…」も使えるようにして、絶対パスにする
fn abs_folder(p: &std::path::Path) -> Result<String, Fail> {
    let p = match (p.strip_prefix("~"), std::env::var_os("HOME")) {
        (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => p.to_path_buf(),
    };
    std::path::absolute(&p)
        .map(|a| a.to_string_lossy().to_string())
        .map_err(|e| {
            Fail::Local(trf!(
                "{} を解決できません: {e}",
                "Can't resolve {}: {e}",
                p.display()
            ))
        })
}

fn deploy_params(skill: &str, cli: CliKind, to: DeployTo, project: Option<String>) -> Value {
    json!({
        "skill": skill, "adapter": cli_name(cli),
        "target": match to { DeployTo::Personal => "personal", DeployTo::Project => "project" },
        "projectId": project,
    })
}

fn toggle_params(skill: &str, cli: CliKind, enable: bool, project: Option<String>) -> Value {
    json!({ "skill": skill, "adapter": cli_name(cli), "enabled": enable, "projectId": project })
}

// plan → apply の2段。--plan があればそれを、なければ --yes のときだけその場で計画して適用する。
fn plan_then_apply(
    plan: Option<String>,
    yes: bool,
    preview: impl FnOnce() -> Result<(&'static str, Value), Fail>,
    hint: &str,
) -> Result<String, Fail> {
    match plan {
        Some(p) => Ok(p),
        None if yes => {
            let (method, params) = preview()?;
            let v = call(method, params)?;
            v["planId"].as_str().map(str::to_string).ok_or_else(|| {
                Fail::Local(tr!("計画IDを取得できませんでした", "Couldn't get the plan ID").into())
            })
        }
        None => Err(Fail::Local(hint.into())),
    }
}

fn abs_path(path: &Path) -> Result<String, Fail> {
    std::path::absolute(path)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| {
            Fail::Local(trf!(
                "{} を解決できません: {e}",
                "Can't resolve {}: {e}",
                path.display()
            ))
        })
}

fn bookmark_cmd(c: BookmarkCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        BookmarkCmd::List { task, run } => (
            call("bookmark_list", json!({ "taskId": task, "runId": run }))?,
            print_bookmarks,
        ),
        BookmarkCmd::Add { run, item } => (
            call("bookmark_add", json!({ "runId": run, "itemId": item }))?,
            print_bookmark_one,
        ),
        BookmarkCmd::Remove { id } => (call("bookmark_remove", json!({ "id": id }))?, print_json),
    })
}

fn bookmark_role(v: &Value) -> &'static str {
    if v["role"] == "user" {
        tr!("自分", "You")
    } else {
        "AI"
    }
}

fn print_bookmarks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            vec![
                s(&b["id"]),
                s(&b["runId"]),
                s(&b["itemId"]),
                bookmark_role(b).to_string(),
                s(&b["excerpt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            "run",
            tr!("項目", "Item"),
            tr!("発言", "From"),
            tr!("要約", "Excerpt"),
        ],
        rows,
    );
}

fn print_bookmark_one(v: &Value) {
    println!("{} {} {}", s(&v["id"]), bookmark_role(v), s(&v["excerpt"]));
}

fn playbook_cmd(c: PlaybookCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        PlaybookCmd::List { query, archived } => (
            call(
                "playbook_list",
                json!({ "q": query, "includeArchived": archived }),
            )?,
            print_playbooks,
        ),
        PlaybookCmd::Get { playbook } => (
            call("playbook_get", json!({ "playbook": playbook }))?,
            print_playbook,
        ),
    })
}

fn tool_cmd(c: ToolCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        ToolCmd::List {
            query,
            kind,
            archived,
        } => (
            call(
                "tool_list",
                json!({ "q": query, "kind": kind.map(value_name), "includeArchived": archived }),
            )?,
            print_tools,
        ),
        ToolCmd::Get { tool } => (call("tool_get", json!({ "tool": tool }))?, print_tool),
        ToolCmd::Register {
            file,
            name,
            purpose,
            usage,
        } => (
            call(
                "tool_register",
                json!({ "path": abs_path(&file)?, "name": name, "purpose": purpose, "usage": usage }),
            )?,
            print_tool_registered,
        ),
        ToolCmd::Update {
            tool,
            name,
            purpose,
            usage,
            file,
        } => {
            let path = file.as_deref().map(abs_path).transpose()?;
            (
                call(
                    "tool_update",
                    json!({ "tool": tool, "name": name, "purpose": purpose, "usage": usage, "path": path }),
                )?,
                print_tool,
            )
        }
        ToolCmd::Archive { tool } => (
            call("tool_archive", json!({ "tool": tool }))?,
            print_archived,
        ),
        ToolCmd::Restore { tool } => (
            call("tool_restore", json!({ "tool": tool }))?,
            print_tool_restored,
        ),
    })
}

fn skill_cmd(c: SkillCmd) -> Result<(Value, Printer), Fail> {
    Ok(match c {
        SkillCmd::List {
            query,
            kind,
            archived,
        } => {
            let kind = kind.map(|k| match k {
                SkillKindArg::Managed => "managed",
                SkillKindArg::Native => "native_reference",
                SkillKindArg::Vendor => "vendor",
            });
            (
                call(
                    "skill_list",
                    json!({ "q": query, "sourceKind": kind, "includeArchived": archived }),
                )?,
                print_skills,
            )
        }
        SkillCmd::Get { skill } => (call("skill_get", json!({ "skill": skill }))?, print_skill),
        SkillCmd::Create {
            name,
            description,
            body,
            body_file,
        } => {
            let body = objective(body, body_file)?.unwrap_or_default();
            (
                call(
                    "skill_create",
                    json!({ "name": name, "description": description, "body": body }),
                )?,
                print_skill_saved,
            )
        }
        SkillCmd::Duplicate { skill } => (
            call("skill_duplicate", json!({ "skill": skill }))?,
            print_skill_saved,
        ),
        SkillCmd::Check { skill } => (
            call("skill_validate", json!({ "skill": skill }))?,
            print_skill_check,
        ),
        SkillCmd::Scan => (call("skill_scan", json!({}))?, print_scanned),
        SkillCmd::InstallBundled => (
            call("skill_install_bundled", json!({}))?,
            print_skill_installed,
        ),
        SkillCmd::Source(c) => match c {
            SkillSourceCmd::List => (call("skill_source_list", json!({}))?, print_skill_sources),
            SkillSourceCmd::Candidates { project } => (
                call("skill_source_candidates", json!({ "projectId": project }))?,
                print_skill_candidates,
            ),
            SkillSourceCmd::Add { path, project } => (
                call(
                    "skill_source_add",
                    json!({ "path": abs_path(&path)?, "projectId": project }),
                )?,
                print_skill_source_added,
            ),
            SkillSourceCmd::Remove { id } => (
                call("skill_source_remove", json!({ "id": id }))?,
                print_skill_source_removed,
            ),
        },
        SkillCmd::File(c) => match c {
            SkillFileCmd::Get { skill, path } => (
                call("skill_file_read", json!({ "skill": skill, "path": path }))?,
                print_skill_file,
            ),
            SkillFileCmd::Put {
                skill,
                path,
                from,
                expected_hash,
            } => {
                let content = read_text(&from)?;
                (
                    call(
                        "skill_save_file",
                        json!({ "skill": skill, "path": path, "content": content, "expectedHash": expected_hash }),
                    )?,
                    print_skill_saved,
                )
            }
        },
        SkillCmd::DeployPlan(a) => (
            call(
                "skill_deploy_plan",
                deploy_params(&a.skill, a.cli, a.to, a.project),
            )?,
            print_deploy_plan,
        ),
        SkillCmd::Deploy { plan, spec, yes } => {
            let plan_id = plan_then_apply(
                plan,
                yes,
                || match (spec.skill, spec.cli, spec.to) {
                    (Some(skill), Some(cli), Some(to)) => Ok((
                        "skill_deploy_plan",
                        deploy_params(&skill, cli, to, spec.project),
                    )),
                    _ => Err(Fail::Local(
                        tr!(
                            "--yes のときは <スキル> --cli --to を指定してください",
                            "With --yes, specify <skill> --cli --to"
                        )
                        .into(),
                    )),
                },
                tr!(
                    "--plan <計画ID> を指定するか、deploy-plan と同じ指定に --yes を付けてください（先に yoke-cli skill deploy-plan で配置先と内容を確認できます）",
                    "Specify --plan <plan ID>, or add --yes to the same options as deploy-plan (review the target and contents first with yoke-cli skill deploy-plan)"
                ),
            )?;
            (
                call("skill_deploy_apply", json!({ "planId": plan_id }))?,
                print_deployed,
            )
        }
        SkillCmd::Undeploy { deployment_id } => (
            call("skill_undeploy", json!({ "deploymentId": deployment_id }))?,
            print_undeployed,
        ),
        SkillCmd::Archive { skill } => (
            call("skill_archive", json!({ "skill": skill }))?,
            print_archived,
        ),
        SkillCmd::Restore { skill } => (
            call("skill_restore", json!({ "skill": skill }))?,
            print_tool_restored,
        ),
        SkillCmd::TogglePlan(a) => (
            call(
                "skill_toggle_plan",
                toggle_params(&a.skill, a.cli, a.enable, a.project),
            )?,
            print_toggle_plan,
        ),
        SkillCmd::Toggle { plan, spec, yes } => {
            let plan_id = plan_then_apply(
                plan,
                yes,
                || {
                    match (spec.skill, spec.cli, spec.enable || spec.disable) {
                    (Some(skill), Some(cli), true) => Ok((
                        "skill_toggle_plan",
                        toggle_params(&skill, cli, spec.enable, spec.project),
                    )),
                    _ => Err(Fail::Local(
                        tr!("--yes のときは <スキル> --cli と --enable か --disable を指定してください", "With --yes, specify <skill> --cli and --enable or --disable")
                            .into(),
                    )),
                }
                },
                tr!(
                    "--plan <計画ID> を指定するか、toggle-plan と同じ指定に --yes を付けてください（先に yoke-cli skill toggle-plan で差分を確認できます）",
                    "Specify --plan <plan ID>, or add --yes to the same options as toggle-plan (review the diff first with yoke-cli skill toggle-plan)"
                ),
            )?;
            (
                call("skill_toggle_apply", json!({ "planId": plan_id }))?,
                print_toggled,
            )
        }
    })
}

fn wait_proposal(id: &str, timeout: u64) -> Result<Value, Fail> {
    if !(1..=300).contains(&timeout) {
        return Err(Fail::Local(
            tr!(
                "--timeout は1〜300秒で指定してください",
                "--timeout must be 1–300 seconds"
            )
            .into(),
        ));
    }
    Ok(client::call(
        "proposal_wait",
        json!({ "id": id, "timeoutSec": timeout }),
        Duration::from_secs(timeout + 30),
    )?)
}

fn knowledge_kind(k: KnowledgeKind) -> &'static str {
    match k {
        KnowledgeKind::Memory => "memory",
        KnowledgeKind::Rule => "rule",
    }
}

fn exit_code_of(code: &str) -> u8 {
    match code {
        "CONFLICT" => 2,
        "NOT_FOUND" => 4,
        "DENIED" => 5,
        _ => 1,
    }
}

fn print_json(v: &Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
    );
}

fn report(f: Fail, json_out: bool) -> ExitCode {
    let (error, exit) = match f {
        Fail::Local(m) => (
            json!({ "code": "VALIDATION", "message": m, "retryable": false }),
            1,
        ),
        Fail::Call(CallError::Connect { socket, reason }) => (
            json!({
                "code": "UNAVAILABLE",
                "message": trf!("yoke に接続できません。yoke を起動してください（{}: {reason}）", "Can't connect to yoke. Start yoke ({}: {reason})", socket.display()),
                "retryable": true,
            }),
            3,
        ),
        Fail::Call(CallError::App(e)) => {
            let exit = exit_code_of(e["code"].as_str().unwrap_or(""));
            (e, exit)
        }
    };
    if json_out {
        print_json(&json!({ "ok": false, "error": error }));
    } else {
        eprintln!(
            "{}",
            trf!(
                "エラー（{}）: {}",
                "Error ({}): {}",
                error["code"].as_str().unwrap_or("?"),
                error["message"].as_str().unwrap_or("")
            )
        );
    }
    ExitCode::from(exit)
}

fn main() -> ExitCode {
    // --help の文言もこの言語で作る
    yoke_i18n::set_lang(client::language());
    let cli = Cli::parse();
    match execute(cli.cmd) {
        Ok((data, printer)) => {
            if cli.json {
                print_json(&json!({ "ok": true, "data": data }));
            } else {
                printer(&data);
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, cli.json),
    }
}

// ---- 人向けの表示 ----

fn print_pretty(v: &Value) {
    print_json(v);
}

fn note(v: &Value) {
    if let Some(n) = v["note"].as_str() {
        println!("{}", trf!("※ {n}", "Note: {n}"));
    }
}

fn print_status(v: &Value) {
    let c = &v["caller"];
    let caller = match c["kind"].as_str() {
        Some("run") => trf!(
            "セッション {}（{}・エージェント {}）",
            "Session {} ({}, agent {})",
            s(&c["runId"]),
            s(&c["taskTitle"]),
            s(&c["agentName"])
        ),
        _ => tr!("人（端末）", "person (terminal)").into(),
    };
    kv(&[
        (tr!("版", "Version"), s(&v["version"])),
        (tr!("モード", "Mode"), s(&v["mode"])),
        (tr!("データフォルダ", "Data folder"), s(&v["dataDir"])),
        (tr!("ソケット", "Socket"), s(&v["socket"])),
        (
            tr!("稼働中のセッション", "Running sessions"),
            s(&v["liveRuns"]),
        ),
        (tr!("呼び出し元", "Caller"), caller),
    ]);
}

fn agent_label(icon: &Value, name: &Value) -> String {
    match icon.as_str().filter(|i| !i.is_empty()) {
        Some(i) => format!("{i} {}", s(name)),
        None => s(name),
    }
}

fn print_agents(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["id"]),
                format!(
                    "{}{}",
                    agent_label(&a["config"]["icon"], &a["name"]),
                    if a["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                s(&a["config"]["adapter"]),
                s(&a["runCount"]),
                time(&a["lastStartedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            "CLI",
            tr!("起動回数", "Launches"),
            tr!("最後の起動", "Last launched"),
        ],
        rows,
    );
}

fn print_agent(v: &Value) {
    let c = &v["config"];
    let st = &v["stats"];
    kv(&[
        (tr!("名前", "Name"), agent_label(&c["icon"], &v["name"])),
        ("ID", s(&v["id"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("概要", "Summary"), s(&c["summary"])),
        ("CLI", s(&c["adapter"])),
        (tr!("モデル", "Model"), s(&c["model"])),
        (
            tr!("役割の指示", "Role instructions"),
            trf!(
                "{}文字",
                "{} characters",
                c["instructions"].as_str().map_or(0, |t| t.chars().count())
            ),
        ),
        (tr!("起動回数", "Launches"), s(&st["runs"])),
        (tr!("稼働中", "Running"), s(&st["live"])),
        (
            tr!("最後の起動", "Last launched"),
            time(&st["lastStartedAt"]),
        ),
    ]);
}

fn print_imported(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}: {}（{}・版{}）",
            "{}: {} ({}, revision {})",
            if v["created"] == json!(true) {
                tr!("作成しました", "Created")
            } else {
                tr!("更新しました", "Updated")
            },
            s(&v["name"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
    let list = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    let ignored = list("ignored");
    if !ignored.is_empty() {
        println!(
            "{}",
            trf!(
                "yokeにない項目は無視しました: {}",
                "Ignored fields not in yoke: {}",
                ignored.join(", ")
            )
        );
    }
    for n in list("notes").into_iter().chain(list("warnings")) {
        println!("{}", trf!("注意: {n}", "Note: {n}"));
    }
}

fn print_exported(v: &Value) {
    match v["writtenTo"].as_str() {
        Some(p) => println!("{}", trf!("書き出しました: {p}", "Exported: {p}")),
        None => print!("{}", v["content"].as_str().unwrap_or("")),
    }
}

fn print_restored(v: &Value) {
    println!(
        "{}",
        trf!(
            "戻しました: {}（{}）",
            "Restored: {} ({})",
            s(&v["name"]),
            s(&v["id"])
        )
    );
    if v["sameName"].as_i64().unwrap_or(0) > 0 {
        println!(
            "{}",
            tr!(
                "同じ名前のエージェントがあります。指定にはIDを使ってください",
                "Another agent has the same name. Use the ID to refer to it"
            )
        );
    }
}

fn print_archived(v: &Value) {
    println!(
        "{}",
        trf!("アーカイブしました: {}", "Archived: {}", s(&v["id"]))
    );
}

fn print_projects(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["id"]),
                s(&p["displayName"]),
                s(&p["openTasks"]),
                s(&p["liveRuns"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("タスク", "Task"),
            tr!("稼働中", "Running"),
        ],
        rows,
    );
}

fn print_project_inspect(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}（{}）",
            "{} ({})",
            s(&v["displayPath"]),
            if v["isRepo"] == json!(true) {
                tr!("Gitのリポジトリ", "Git repository")
            } else {
                tr!("Gitのリポジトリではありません", "not a Git repository")
            }
        )
    );
    for p in v["sameBase"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "追加済み: {}（{}）",
                "Already added: {} ({})",
                s(&p["displayName"]),
                s(&p["id"])
            )
        );
    }
    let rows = v["repos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| vec![s(&r["repo"]), s(&r["branch"]), s(&r["displayPath"])])
        .collect();
    table(
        &[
            tr!("リポジトリ", "Repository"),
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
        ],
        rows,
    );
}

fn print_project_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "変更しました: {}（{}）",
            "Changed: {} ({})",
            s(&v["displayName"]),
            s(&v["id"])
        )
    );
}

fn rows(v: &Value, keys: &[&str]) -> Vec<Vec<String>> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|x| keys.iter().map(|k| s(&x[*k])).collect())
        .collect()
}

fn print_shells(v: &Value) {
    table(
        &[
            "ID",
            tr!("種類", "Kind"),
            tr!("場所", "Location"),
            tr!("稼働", "Live"),
            tr!("実行中", "Running"),
        ],
        v.as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                vec![
                    s(&x["id"]),
                    if x["tool"] == "editor" {
                        s(&x["editor"])
                    } else {
                        s(&x["shell"])
                    },
                    s(&x["cwd"]),
                    s(&x["live"]),
                    s(&x["foreground"]),
                ]
            })
            .collect(),
    );
}

fn print_apps(v: &Value) {
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("使える", "Available"),
        ],
        rows(&v["apps"], &["id", "label", "kind", "available"]),
    );
}

fn print_app_opened(v: &Value) {
    println!(
        "{}",
        trf!(
            "{} で開きました: {}",
            "Opened in {}: {}",
            s(&v["label"]),
            s(&v["path"])
        )
    );
}

fn print_units(v: &Value) {
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
            tr!("稼働中", "Running"),
        ],
        rows(
            &v["units"],
            &["id", "slug", "branchSummary", "displayPath", "liveRuns"],
        ),
    );
}

fn print_worktrees(v: &Value) {
    table(
        &[
            "ID",
            tr!("ブランチ", "Branch"),
            tr!("場所", "Location"),
            tr!("稼働中", "Running"),
        ],
        rows(v, &["id", "branch", "displayPath", "liveRuns"]),
    );
}

// 本線で試す（DEC-20261203-try-on-main-clone）の状態・結果
fn print_main_test(v: &Value) {
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    if v.get("restored").is_some() {
        if v["restored"].as_bool() == Some(true) {
            println!(
                "{}",
                trf!(
                    "本線のクローン {} を {} へ戻しました",
                    "Put the main clone {} back on {}",
                    s(&v["main"]),
                    s(&v["branch"])
                )
            );
        } else {
            println!(
                "{}",
                trf!(
                    "本線のクローン {} には触れず、記録を消しました",
                    "Cleared the record without touching the main clone {}",
                    s(&v["main"])
                )
            );
        }
        return;
    }
    let main = &v["main"];
    println!(
        "{}",
        trf!(
            "本線のクローン: {}（{}）",
            "Main clone: {} ({})",
            s(&main["display"]),
            if main["branch"].is_string() {
                s(&main["branch"])
            } else {
                "detached".into()
            }
        )
    );
    if let Some(src) = v["source"].as_object() {
        println!(
            "{}",
            trf!(
                "作業フォルダ: {}（{}）",
                "Working folder: {} ({})",
                s(&src["display"]),
                s(&src["branch"])
            )
        );
    }
    match v["active"].as_object() {
        Some(a) => {
            println!(
                "{}",
                trf!(
                    "持ち込み中: {}（{}）・戻す先 {}",
                    "Brought in: {} ({}), restores to {}",
                    s(&a["sourceDisplay"]),
                    s(&a["sourceBranch"]),
                    s(&a["returnBranch"])
                )
            );
            if v["refreshed"].as_bool() == Some(true) {
                println!(
                    "{}",
                    tr!(
                        "前に持ち込んだものを、今の状態に置き換えました",
                        "Replaced what was brought in before with the current state"
                    )
                );
            }
        }
        None => println!("{}", tr!("持ち込んでいません", "Nothing is brought in")),
    }
    for (k, label) in [
        ("startBlockers", tr!("持ち込めない理由", "Can't bring in")),
        ("endBlockers", tr!("戻せない理由", "Can't restore")),
    ] {
        for w in v[k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            println!("{label}: {w}");
        }
    }
    if v["moved"].as_bool() == Some(true) {
        println!(
            "{}",
            tr!(
                "本線が持ち込んだ状態から別の所へ移っています（end --forget で記録だけ消せます）",
                "The main clone has moved away from the brought-in state (end --forget clears only the record)"
            )
        );
    }
}

fn print_changes(v: &Value) {
    let one = |r: &Value| {
        println!("{} {}", s(&r["rootDisplay"]), s(&r["branch"]));
        for f in r["files"].as_array().into_iter().flatten() {
            let st = if f["untracked"] == true {
                "??".to_string()
            } else {
                format!("{}{}", s(&f["staged"]), s(&f["unstaged"]))
            };
            println!("  {st} {}", s(&f["path"]));
        }
    };
    match v["repos"].as_array() {
        Some(a) => a.iter().for_each(one),
        None => one(v),
    }
}

fn print_git_diff(v: &Value) {
    let d = &v["diff"];
    if d["binary"] == true {
        println!("{}", tr!("バイナリファイルです", "Binary file"));
    } else {
        print!("{}", d["text"].as_str().unwrap_or(""));
    }
    if d["truncated"] == true {
        println!(
            "{}",
            tr!(
                "\n※ 大きいため途中までです",
                "\nNote: truncated because it is large"
            )
        );
    }
}

fn print_project_added(v: &Value) {
    println!(
        "{}",
        trf!(
            "追加しました: {}（{}）",
            "Added: {} ({})",
            s(&v["displayName"]),
            s(&v["id"])
        )
    );
}

fn print_tasks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            vec![
                s(&t["id"]),
                s(&t["title"]),
                s(&t["projectName"]),
                s(&t["revision"]),
                s(&t["liveRuns"]),
                time(&t["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("タイトル", "Title"),
            tr!("プロジェクト", "Project"),
            tr!("版", "Revision"),
            tr!("稼働中", "Running"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

fn print_task(v: &Value) {
    kv(&[
        (tr!("タイトル", "Title"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("プロジェクト", "Project"), s(&v["projectName"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("アーカイブ", "Archived"), time(&v["archivedAt"])),
        (tr!("更新", "Updated"), time(&v["updatedAt"])),
    ]);
    if let Some(o) = v["objective"].as_str().filter(|o| !o.trim().is_empty()) {
        println!("\n{o}");
    }
}

fn print_task_saved(v: &Value) {
    let state = if v["archivedAt"].is_string() {
        tr!("・アーカイブ済み", ", archived")
    } else {
        ""
    };
    println!(
        "{}",
        trf!(
            "保存しました: {}（{}・版{}{state}）",
            "Saved: {} ({}, revision {}{state})",
            s(&v["title"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
}

fn print_skills(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            vec![
                s(&k["id"]),
                if k["archivedAt"].is_null() {
                    s(&k["name"])
                } else {
                    trf!("{}（アーカイブ）", "{} (archived)", s(&k["name"]))
                },
                skill_kind_label(&k["sourceKind"]),
                format!(
                    "Claude {} / Codex {}",
                    k["deployedClaude"].as_i64().unwrap_or(0),
                    k["deployedCodex"].as_i64().unwrap_or(0)
                ),
                s(&k["description"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("配置", "Deployed"),
            tr!("説明", "Description"),
        ],
        rows,
    );
}

// スキルの種類の表示名（画面と同じ。DEC-20261128-skill-kind-names）
fn skill_kind_label(v: &Value) -> String {
    match v.as_str() {
        Some("managed") => tr!("yokeで作成", "Created in yoke").into(),
        Some("native_reference") => tr!("既存のフォルダ", "Existing folder").into(),
        Some("vendor") => tr!("外部管理（編集不可）", "Managed externally (read-only)").into(),
        _ => s(v),
    }
}

fn print_skill(v: &Value) {
    kv(&[
        ("ID", s(&v["id"])),
        (tr!("名前", "Name"), s(&v["name"])),
        (tr!("説明", "Description"), s(&v["description"])),
        (tr!("種類", "Kind"), skill_kind_label(&v["sourceKind"])),
        (tr!("版", "Revision"), s(&v["revision"])),
        (tr!("フォルダ", "Folder"), s(&v["bundleDisplay"])),
        (
            tr!("ファイル", "Files"),
            trf!("{}件", "{}", v["files"].as_array().map_or(0, Vec::len)),
        ),
    ]);
    for (key, label) in [("claudeCode", "Claude Code"), ("codex", "Codex")] {
        let a = &v["availability"][key];
        println!(
            "{}",
            trf!(
                "{label}: {}（{}）",
                "{label}: {} ({})",
                s(&a["label"]),
                s(&a["state"])
            )
        );
    }
    print_diagnostics(&v["check"]["diagnostics"]);
    let deps: Vec<Vec<String>> = v["deployments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["state"] == "deployed")
        .map(|d| {
            vec![
                s(&d["id"]),
                s(&d["adapter"]),
                s(&d["effectiveState"]),
                s(&d["targetDisplay"]),
            ]
        })
        .collect();
    println!("{}", tr!("\n配置:", "\nDeployments:"));
    table(
        &[
            tr!("配置ID", "Deployment ID"),
            "CLI",
            tr!("状態", "Status"),
            tr!("配置先", "Target"),
        ],
        deps,
    );
    let dup = v["collisions"].as_array().map_or(0, Vec::len);
    if dup > 0 {
        println!(
            "{}",
            trf!(
                "注意: 同じ名前のスキルが他に{dup}件あります",
                "Note: {dup} other skills have the same name"
            )
        );
    }
}

fn print_diagnostics(d: &Value) {
    for x in d.as_array().into_iter().flatten() {
        let sev = match x["severity"].as_str() {
            Some("error") => tr!("エラー", "Error"),
            Some("warning") => tr!("警告", "Warning"),
            _ => tr!("情報", "Info"),
        };
        println!("{sev}: {}", s(&x["message"]));
    }
}

fn print_default_models(v: &Value) {
    let show = |x: &Value| {
        x.as_str().map_or(
            tr!("（CLIの既定）", "(CLI default)").to_string(),
            str::to_string,
        )
    };
    kv(&[
        ("Claude Code", show(&v["claudeCode"])),
        ("Codex", show(&v["codex"])),
    ]);
}

fn print_skill_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "保存しました: {}（{}・版{}）",
            "Saved: {} ({}, revision {})",
            s(&v["name"]),
            s(&v["id"]),
            s(&v["revision"])
        )
    );
    print_diagnostics(&v["check"]["diagnostics"]);
}

fn print_skill_check(v: &Value) {
    let n = v["diagnostics"].as_array().map_or(0, Vec::len);
    if n == 0 {
        println!(
            "{}",
            tr!(
                "問題はありません（スクリプトは実行していません）",
                "No problems (scripts weren't run)"
            )
        );
    } else {
        print_diagnostics(&v["diagnostics"]);
    }
}

fn print_scanned(v: &Value) {
    println!(
        "{}",
        trf!("読み直しました: {}件", "Rescanned: {}", s(&v["found"]))
    );
}

fn print_skill_sources(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            vec![
                s(&x["id"]),
                s(&x["label"]),
                s(&x["adapter"]),
                s(&x["skillCount"]),
                s(&x["displayPath"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            "CLI",
            tr!("スキル数", "Skills"),
            tr!("フォルダ", "Folder"),
        ],
        rows,
    );
}

fn print_skill_candidates(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            vec![
                s(&x["adapter"]),
                s(&x["label"]),
                if x["exists"] == json!(true) {
                    tr!("あり", "Yes")
                } else {
                    tr!("なし", "None")
                }
                .into(),
                if x["registeredId"].is_string() {
                    trf!("登録済み（{}）", "Registered ({})", s(&x["registeredId"]))
                } else {
                    tr!("未登録", "Not registered").into()
                },
                s(&x["path"]),
            ]
        })
        .collect();
    table(
        &[
            "CLI",
            tr!("名前", "Name"),
            tr!("フォルダ", "Folder"),
            tr!("登録", "Registered"),
            tr!("パス", "Path"),
        ],
        rows,
    );
    println!(
        "{}",
        tr!(
            "\n登録するには: yoke-cli skill source add <パス>",
            "\nTo register: yoke-cli skill source add <path>"
        )
    );
}

fn print_skill_source_added(v: &Value) {
    println!(
        "{}",
        trf!(
            "登録しました: {}（{}・スキル{}件）",
            "Registered: {} ({}, skills: {})",
            s(&v["displayPath"]),
            s(&v["id"]),
            s(&v["skillCount"])
        )
    );
}

fn print_skill_source_removed(_: &Value) {
    println!(
        "{}",
        tr!(
            "登録を解除しました（ファイルは削除していません）",
            "Unregistered (files weren't deleted)"
        )
    );
}

fn print_skill_file(v: &Value) {
    println!("# {}  hash={}", s(&v["path"]), s(&v["hash"]));
    if v["binary"] == json!(true) {
        println!(
            "{}",
            tr!("（バイナリのため表示しません）", "(not shown: binary)")
        );
    } else {
        print!("{}", v["text"].as_str().unwrap_or(""));
    }
}

fn print_diff(d: &Value) {
    for l in d["lines"].as_array().into_iter().flatten() {
        let tag = l["tag"].as_str().unwrap_or(" ");
        if tag != " " {
            println!("{tag}{}", l["text"].as_str().unwrap_or(""));
        }
    }
    if d["truncated"] == json!(true) {
        println!("{}", tr!("（差分が長いため途中まで）", "(diff truncated)"));
    }
}

fn print_deploy_plan(v: &Value) {
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        (tr!("配置先", "Target"), s(&v["destDisplay"])),
        (
            tr!("既存", "Existing"),
            if v["replace"] == json!(true) {
                tr!(
                    "yokeが配置したコピーを更新",
                    "updates the copy deployed by yoke"
                )
                .into()
            } else {
                tr!("なし（新規）", "none (new)").to_string()
            },
        ),
        (tr!("反映のタイミング", "Takes effect"), s(&v["timing"])),
    ]);
    println!("{}", tr!("\nコピーするファイル:", "\nFiles to copy:"));
    for f in v["files"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "  {}（{}バイト）",
                "  {} ({} bytes)",
                s(&f["path"]),
                s(&f["size"])
            )
        );
    }
    for n in v["notes"].as_array().into_iter().flatten() {
        println!("{}", trf!("・{}", "- {}", s(n)));
    }
    println!(
        "{}",
        trf!(
            "\n配置するには: yoke-cli skill deploy --plan {}（15分有効）",
            "\nTo deploy: yoke-cli skill deploy --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
}

fn print_deployed(v: &Value) {
    println!(
        "{}",
        trf!(
            "配置しました: {}（配置ID {}）",
            "Deployed: {} (deployment ID {})",
            s(&v["dest"]),
            s(&v["deploymentId"])
        )
    );
}

fn print_undeployed(_: &Value) {
    println!(
        "{}",
        tr!(
            "配置を外しました（コピーは yoke の管理領域へ移しました。原本は残っています）",
            "Undeployed (the copy was moved to yoke's managed area; the original remains)"
        )
    );
}

fn print_toggle_plan(v: &Value) {
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        (tr!("変更するファイル", "File to change"), s(&v["target"])),
    ]);
    println!("{}", tr!("\n差分:", "\nDiff:"));
    print_diff(&v["diff"]);
    for n in v["notes"].as_array().into_iter().flatten() {
        println!("{}", trf!("・{}", "- {}", s(n)));
    }
    println!(
        "{}",
        trf!(
            "\n変更するには: yoke-cli skill toggle --plan {}（15分有効）",
            "\nTo change: yoke-cli skill toggle --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
}

fn print_toggled(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}にしました",
            "Set to {}",
            if v["enabled"] == json!(true) {
                tr!("有効", "enabled")
            } else {
                tr!("無効", "disabled")
            }
        )
    );
}

fn print_skill_installed(v: &Value) {
    println!(
        "{}: {}",
        if v["created"].as_bool() == Some(true) {
            tr!("追加しました", "Added")
        } else {
            tr!("追加済みです", "Already added")
        },
        s(&v["id"])
    );
    println!(
        "{}",
        trf!(
            "CLI へ配置するには: yoke-cli skill deploy-plan {} --cli claude_code --to personal",
            "To deploy to a CLI: yoke-cli skill deploy-plan {} --cli claude_code --to personal",
            s(&v["id"])
        )
    );
}

fn tool_kind_label(v: &Value) -> String {
    match v.as_str() {
        Some("script") => tr!("スクリプト", "Script").into(),
        Some("openapi") => "OpenAPI".into(),
        Some("other") => tr!("ファイル", "File").into(),
        _ => s(v),
    }
}

fn tool_file_label(v: &Value) -> String {
    format!(
        "{}{}",
        s(&v["sourceDisplay"]),
        if v["fileExists"] == json!(false) {
            tr!("（ファイルなし）", " (file missing)")
        } else {
            ""
        }
    )
}

fn print_playbooks(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            vec![
                s(&b["id"]),
                format!(
                    "{}{}",
                    s(&b["name"]),
                    if b["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                s(&b["stepCount"]),
                s(&b["useWhen"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("段", "Steps"),
            tr!("使う場面", "Use when"),
        ],
        rows,
    );
}

fn print_playbook(v: &Value) {
    kv(&[
        (tr!("名前", "Name"), s(&v["name"])),
        ("ID", s(&v["id"])),
        (tr!("使う場面", "Use when"), s(&v["useWhen"])),
        (tr!("エージェント", "Agent"), s(&v["profileName"])),
        (tr!("終わりの条件", "Done when"), s(&v["doneWhen"])),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    println!();
    for (i, st) in v["steps"].as_array().into_iter().flatten().enumerate() {
        let mut line = format!("{}. {}", i + 1, s(&st["text"]));
        if let Some(k) = st["skill"].as_str() {
            line.push_str(&format!(" [{}: {k}]", tr!("スキル", "skill")));
        }
        if let Some(d) = st["doneWhen"].as_str().filter(|d| !d.is_empty()) {
            line.push_str(&format!(" — {}: {d}", tr!("終わり", "done when")));
        }
        println!("{line}");
    }
    if let Some(r) = v["request"].as_str().filter(|r| !r.is_empty()) {
        println!("\n{}\n{r}", tr!("頼むことのひな形：", "Request template:"));
    }
}

fn print_tools(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            vec![
                s(&t["id"]),
                format!(
                    "{}{}",
                    s(&t["name"]),
                    if t["archivedAt"].is_null() {
                        ""
                    } else {
                        tr!("（アーカイブ済み）", " (archived)")
                    }
                ),
                tool_kind_label(&t["kind"]),
                s(&t["agentCount"]),
                s(&t["purpose"]),
                tool_file_label(t),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("名前", "Name"),
            tr!("種類", "Kind"),
            tr!("エージェント", "Agents"),
            tr!("用途", "Purpose"),
            tr!("ファイル", "File"),
        ],
        rows,
    );
}

fn print_tool(v: &Value) {
    let names = v["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| s(&a["name"]))
        .collect::<Vec<_>>()
        .join(tr!("、", ", "));
    kv(&[
        (tr!("名前", "Name"), s(&v["name"])),
        ("ID", s(&v["id"])),
        (tr!("種類", "Kind"), tool_kind_label(&v["kind"])),
        (tr!("用途", "Purpose"), s(&v["purpose"])),
        (tr!("呼び方", "Usage"), s(&v["usage"])),
        (tr!("ファイル", "File"), tool_file_label(v)),
        (tr!("エージェント", "Agents"), s(&json!(names))),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    if let Some(e) = v["apiError"].as_str() {
        println!("\n{e}");
    }
    let api = &v["api"];
    if api.is_object() {
        println!();
        kv(&[
            ("API", s(&api["title"])),
            (tr!("APIの版", "API version"), s(&api["version"])),
            (
                tr!("接続先", "Servers"),
                api["servers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            (tr!("エンドポイント", "Endpoints"), s(&api["endpointCount"])),
        ]);
        println!();
        let rows = api["endpoints"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| vec![s(&e["method"]), s(&e["path"]), s(&e["summary"])])
            .collect();
        table(
            &[
                tr!("メソッド", "Method"),
                tr!("パス", "Path"),
                tr!("概要", "Summary"),
            ],
            rows,
        );
    }
}

fn print_tool_registered(v: &Value) {
    println!(
        "{}",
        if v["created"] == json!(true) {
            trf!(
                "登録しました: {}（{}・{}）",
                "Registered: {} ({}, {})",
                s(&v["name"]),
                s(&v["id"]),
                tool_kind_label(&v["kind"])
            )
        } else {
            trf!(
                "登録済みです（変更していません）: {}（{}）",
                "Already registered (nothing changed): {} ({})",
                s(&v["name"]),
                s(&v["id"])
            )
        }
    );
}

fn print_tool_restored(v: &Value) {
    println!("{}", trf!("戻しました: {}", "Restored: {}", s(&v["id"])));
}

fn print_knowledge_list(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            vec![
                s(&k["id"]),
                s(&k["title"]),
                s(&k["kind"]),
                s(&k["scopeKind"]),
                time(&k["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("タイトル", "Title"),
            tr!("種類", "Kind"),
            tr!("範囲", "Scope"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

fn print_knowledge(v: &Value) {
    kv(&[
        (tr!("タイトル", "Title"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("種類", "Kind"), s(&v["kind"])),
        (tr!("範囲", "Scope"), s(&v["scopeKind"])),
        (tr!("版", "Revision"), s(&v["revision"])),
    ]);
    if let Some(b) = v["body"].as_str() {
        println!("\n{b}");
    }
}

fn print_knowledge_saved(v: &Value) {
    println!(
        "{}",
        trf!(
            "登録しました: {}（{}）",
            "Registered: {} ({})",
            s(&v["title"]),
            s(&v["id"])
        )
    );
}

fn run_state(r: &Value) -> String {
    if r["openApprovals"].as_i64().unwrap_or(0) > 0 {
        return tr!("承認待ち", "Needs approval").into();
    }
    match r["processState"].as_str() {
        Some("running") => s(&r["activityState"]),
        _ => s(&r["processState"]),
    }
}

fn session_rows(v: &Value) -> Vec<Vec<String>> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let name = r["sessionTitle"]
                .as_str()
                .or(r["taskTitle"].as_str())
                .unwrap_or("");
            vec![
                s(&r["runId"]),
                s(&r["sessionId"]),
                agent_label(&r["agentIcon"], &json!(name)),
                s(&r["adapter"]),
                run_state(r),
                time(&r["startedAt"]),
            ]
        })
        .collect()
}

fn print_sessions(v: &Value) {
    table(
        &[
            "RUN",
            tr!("セッション", "Session"),
            tr!("名前", "Name"),
            "CLI",
            tr!("状態", "Status"),
            tr!("開始", "Started"),
        ],
        session_rows(v),
    );
}

fn print_session(v: &Value) {
    kv(&[
        (tr!("名前", "Name"), s(&v["title"])),
        ("ID", s(&v["id"])),
        (tr!("タスク", "Task"), s(&v["taskTitle"])),
        ("CLI", s(&v["adapter"])),
        (
            tr!("再開", "Resumable"),
            if v["canResume"] == json!(true) {
                tr!("できる", "yes")
            } else {
                tr!("できない", "no")
            }
            .into(),
        ),
    ]);
    println!();
    print_sessions(&v["runs"]);
}

fn print_plan(v: &Value) {
    let ip = &v["initialPrompt"];
    let prompt = if ip["send"] == json!(true) {
        trf!(
            "送る（{}文字）",
            "will be sent ({} characters)",
            s(&ip["chars"])
        )
    } else if ip["requested"] == json!(true) {
        trf!("送れない（{}）", "can't be sent ({})", s(&ip["reason"]))
    } else {
        tr!("送らない", "not sent").into()
    };
    kv(&[
        (tr!("計画ID", "Plan ID"), s(&v["planId"])),
        ("CLI", s(&v["adapter"])),
        (tr!("エージェント", "Agent"), s(&v["profileName"])),
        (tr!("名前", "Name"), s(&v["sessionName"])),
        (tr!("作業フォルダ", "Working folder"), s(&v["cwdDisplay"])),
        (tr!("最初のメッセージ", "First message"), prompt),
        (tr!("文脈", "Context"), context_line(&v["context"])),
    ]);
    let warnings = v["profileIssues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["severity"] == "warning")
        .filter_map(|i| i["message"].as_str())
        .chain(
            v["integration"]["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    for w in warnings {
        println!("{}", trf!("注意: {w}", "Note: {w}"));
    }
    println!(
        "{}",
        trf!(
            "\n起動するには: yoke-cli session launch --plan {}（15分有効）",
            "\nTo launch: yoke-cli session launch --plan {} (valid for 15 minutes)",
            s(&v["planId"])
        )
    );
    note(v);
}

// 起動前の文脈の見積もり（DEC-20261205-context-estimate-and-measure）。CLI 本体の指示・ツールの定義は含まない
fn context_line(c: &Value) -> String {
    if !c.is_object() {
        return "—".into();
    }
    let files = c["sources"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["load"] == "start" && x["path"].is_string())
                .count()
        })
        .unwrap_or(0);
    let mut out = trf!(
        "約{}トークン＋CLI本体（指示ファイル{}件・{}）",
        "about {} tokens + the CLI itself ({} instruction files, {})",
        s(&c["startTokens"]),
        files,
        s(&c["cliContext"])
    );
    if let Some(m) = c["measured"]["tokens"].as_i64() {
        out.push_str(&trf!("。前回の実測 {m}", ". Last measured {m}"));
    }
    out
}

// 使っていないスキル（DEC-20261205-unused-skill-notice）
fn print_agent_usage(v: &Value) {
    println!(
        "{}",
        trf!(
            "直近の起動 {} 回（Claude Code）",
            "{} recent launches (Claude Code)",
            s(&v["runs"])
        )
    );
    let mut rows: Vec<Vec<String>> = vec![];
    for (kind, key, label) in [
        (tr!("スキル", "Skill"), "skills", "name"),
        (tr!("知識", "Knowledge"), "knowledge", "title"),
    ] {
        for x in v[key].as_array().into_iter().flatten() {
            rows.push(vec![
                kind.to_string(),
                s(&x[label]),
                format!("{}/{}", s(&x["invocations"]), s(&x["launches"])),
                if x["unused"] == json!(true) {
                    tr!("未使用", "unused").into()
                } else {
                    String::new()
                },
            ]);
        }
    }
    table(
        &[
            tr!("種類", "Kind"),
            tr!("名前", "Name"),
            tr!("呼ばれた/起動", "Invoked/launches"),
            "",
        ],
        rows,
    );
}

// 振り返り（DEC-20261205-context-review）
fn print_session_context(v: &Value) {
    let start = if v["resumed"] == true {
        tr!("再開時", "At resume")
    } else {
        tr!("起動時", "At start")
    };
    kv(&[
        (start, s(&v["firstTokens"])),
        (
            tr!("見積もり", "Estimate"),
            s(&v["estimate"]["startTokens"]),
        ),
        (tr!("最大", "Peak"), s(&v["peakTokens"])),
        (tr!("今", "Now"), s(&v["current"]["usedTokens"])),
        (tr!("圧縮", "Compactions"), s(&v["compactions"])),
    ]);
    let loads: Vec<Vec<String>> = v["loads"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| vec![s(&l["chars"]), s(&l["loadReason"]), s(&l["path"])])
        .collect();
    if !loads.is_empty() {
        println!();
        table(
            &[
                tr!("文字", "Chars"),
                tr!("理由", "Reason"),
                tr!("読まれた指示ファイル", "Instruction files read"),
            ],
            loads,
        );
    }
    let heavy: Vec<Vec<String>> = v["heavyOutputs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| vec![s(&o["tokens"]), s(&o["tool"]), s(&o["summary"])])
        .collect();
    if !heavy.is_empty() {
        println!();
        table(
            &[
                tr!("トークン", "Tokens"),
                tr!("ツール", "Tool"),
                tr!("大きかった出力", "Largest outputs"),
            ],
            heavy,
        );
    }
}

// 内訳の種類の名前（DEC-20261212-context-trend-analysis）
fn ctx_part_label(kind: &str) -> String {
    match kind {
        "start" => tr!(
            "最初から（指示・CLI本体・要約）",
            "From the start (instructions, CLI, summary)"
        ),
        "toolResult" => tr!("ツールの結果", "Tool results"),
        "toolInput" => tr!("ツールへの入力", "Tool inputs"),
        "user" => tr!("発言", "Your messages"),
        "assistant" => tr!("応答の文", "Reply text"),
        "cli" => tr!("CLI が足した文", "Added by the CLI"),
        "other" => tr!("その他（考え・画像など）", "Other (thinking, images, ...)"),
        _ => kind,
    }
    .to_string()
}

fn print_context_analysis(v: &Value) {
    if v["available"] != true {
        println!("{}", s(&v["reason"]));
        return;
    }
    let c = &v["cache"];
    let input = c["read"].as_u64().unwrap_or(0)
        + c["write"].as_u64().unwrap_or(0)
        + c["uncached"].as_u64().unwrap_or(0);
    let hit = if input > 0 {
        format!(
            "{:.0}%",
            c["read"].as_u64().unwrap_or(0) as f64 * 100.0 / input as f64
        )
    } else {
        "-".into()
    };
    kv(&[
        (tr!("今", "Now"), s(&v["current"])),
        (
            tr!("会話の始まり", "Conversation start"),
            s(&v["firstTokens"]),
        ),
        (
            tr!(
                "CLI本体など（始まり−見積もり）",
                "CLI itself etc. (start - estimate)"
            ),
            s(&v["cliTokens"]),
        ),
        (tr!("応答", "Responses"), s(&c["steps"])),
        (tr!("キャッシュから読んだ割合", "Read from cache"), hit),
        (tr!("出力", "Output"), s(&c["output"])),
        (
            tr!("圧縮", "Compactions"),
            v["compactions"]
                .as_array()
                .map_or(0, |a| a.len())
                .to_string(),
        ),
    ]);
    let parts: Vec<Vec<String>> = v["breakdown"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["tokens"]),
                ctx_part_label(p["kind"].as_str().unwrap_or("")),
            ]
        })
        .collect();
    if !parts.is_empty() {
        println!();
        table(
            &[
                tr!("トークン", "Tokens"),
                tr!("今の中身（概算）", "What fills it now (estimate)"),
            ],
            parts,
        );
    }
    let reqs: Vec<Vec<String>> = v["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let top = r["top"]
                .as_array()
                .and_then(|a| a.first())
                .map(|a| {
                    let tool = a["tool"]
                        .as_str()
                        .map(|t| format!("{t} "))
                        .unwrap_or_default();
                    format!("{tool}{} ({})", s(&a["label"]), s(&a["tokens"]))
                })
                .unwrap_or_default();
            let secs = r["durationMs"]
                .as_i64()
                .map(|ms| format!("{}s", ms / 1000))
                .unwrap_or_else(|| "-".into());
            let delta = match r["delta"].as_i64() {
                Some(d) if d >= 0 => format!("+{d}"),
                Some(d) => d.to_string(),
                None => "-".into(),
            };
            vec![
                delta,
                s(&r["steps"]),
                s(&r["tools"]),
                secs,
                s(&r["text"]),
                top,
            ]
        })
        .collect();
    if !reqs.is_empty() {
        println!();
        table(
            &[
                tr!("増えた", "Growth"),
                tr!("応答", "Resp."),
                tr!("ツール", "Tools"),
                tr!("時間", "Time"),
                tr!("依頼", "Request"),
                tr!("いちばん大きく入ったもの", "Largest addition"),
            ],
            reqs,
        );
    }
    let comps: Vec<Vec<String>> = v["compactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| vec![s(&c["ts"]), s(&c["preTokens"]), s(&c["postTokens"])])
        .collect();
    if !comps.is_empty() {
        println!();
        table(
            &[
                tr!("圧縮", "Compaction"),
                tr!("前", "Before"),
                tr!("後", "After"),
            ],
            comps,
        );
    }
    let reps: Vec<Vec<String>> = v["repeats"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            vec![
                s(&r["count"]),
                s(&r["tokens"]),
                s(&r["tool"]),
                s(&r["label"]),
            ]
        })
        .collect();
    if !reps.is_empty() {
        println!();
        table(
            &[
                tr!("回", "Times"),
                tr!("トークン", "Tokens"),
                tr!("ツール", "Tool"),
                tr!("繰り返し読んだ・動かしたもの", "Read or run repeatedly"),
            ],
            reps,
        );
    }
    let subs: Vec<Vec<String>> = v["subagents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["used"]),
                s(&a["returned"]),
                s(&a["agentType"]),
                s(&a["label"]),
            ]
        })
        .collect();
    if !subs.is_empty() {
        println!();
        table(
            &[
                tr!("使った", "Used"),
                tr!("返した", "Returned"),
                tr!("種類", "Type"),
                tr!("サブエージェント", "Subagent"),
            ],
            subs,
        );
    }
}

fn print_context_recent(v: &Value) {
    let rows = v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            vec![
                s(&r["runId"]),
                s(&r["ctxFirstTokens"]),
                s(&r["ctxPeakTokens"]),
                s(&r["ctxCompactions"]),
                format!(
                    "{} / {}",
                    s(&r["projectName"]),
                    r["sessionTitle"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| s(&r["taskTitle"]))
                ),
            ]
        })
        .collect();
    table(
        &[
            "RUN",
            tr!("起動時", "At start"),
            tr!("最大", "Peak"),
            tr!("圧縮", "Compactions"),
            tr!("セッション", "Session"),
        ],
        rows,
    );
}

// 指示ファイルの診断（DEC-20261205-instruction-file-diagnosis）
fn print_context_check(v: &Value) {
    println!(
        "{}",
        trf!(
            "{}（{}・{}）：起動時 約{}トークン、条件つき 約{}",
            "{} ({}, {}): about {} tokens at start, {} conditional",
            s(&v["cwd"]),
            s(&v["adapter"]),
            s(&v["cliContext"]),
            s(&v["startTokens"]),
            s(&v["conditionalTokens"])
        )
    );
    let rows = v["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            vec![
                s(&f["tokens"]),
                s(&f["load"]),
                s(&f["scope"]),
                if f["tracked"] == json!(true) {
                    "git".into()
                } else {
                    String::new()
                },
                s(&f["label"]),
            ]
        })
        .collect();
    table(
        &[
            tr!("トークン", "Tokens"),
            tr!("読み込み", "Load"),
            tr!("範囲", "Scope"),
            "",
            tr!("ファイル", "File"),
        ],
        rows,
    );
    println!();
    let rows = v["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            vec![
                s(&f["id"]),
                s(&f["kind"]),
                match f["line"].as_u64() {
                    Some(l) => format!("{}:{l}", s(&f["label"])),
                    None => s(&f["label"]),
                },
                s(&f["message"]),
                s(&f["fix"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("種類", "Kind"),
            tr!("場所", "Where"),
            tr!("内容", "Finding"),
            tr!("直し方", "Fix"),
        ],
        rows,
    );
}

fn print_context_fix_plan(v: &Value) {
    println!("{} — {}", s(&v["fixLabel"]), s(&v["path"]));
    for l in v["diff"]["lines"].as_array().into_iter().flatten() {
        if l["tag"] != " " {
            println!("{}{}", s(&l["tag"]), s(&l["text"]));
        }
    }
    for w in v["warnings"].as_array().into_iter().flatten() {
        println!("{}", trf!("注意: {}", "Note: {}", s(w)));
    }
    println!(
        "{}",
        tr!(
            "\n直すには同じ指定に --yes を付けてください",
            "\nTo fix, add --yes to the same command"
        )
    );
}

fn print_context_fixed(v: &Value) {
    println!(
        "{}",
        trf!(
            "{} を直しました（元の中身: {}）",
            "Fixed {} (original kept at {})",
            s(&v["path"]),
            s(&v["backup"])
        )
    );
    if v["knowledgeId"].is_string() {
        println!(
            "{}",
            trf!(
                "ライブラリに知識 {} を作りました（常に渡す・必要なときだけ）",
                "Created knowledge {} in the library (always pass, only when needed)",
                s(&v["knowledgeId"])
            )
        );
    }
}

// 新しいセッションで続ける（DEC-20261205-continue-in-new-session）：引き継ぎメモと計画
fn print_continue_plan(v: &Value) {
    println!("{}", s(&v["handoff"]));
    println!("---");
    print_plan(&v["plan"]);
}

fn print_continued(v: &Value) {
    print_launched(v);
    if let Some(r) = v["stoppedRunId"].as_str() {
        println!(
            "{}",
            trf!(
                "元のセッション {r} に終了を送りました",
                "Sent quit to the original session {r}"
            )
        );
    }
}

fn print_launched(v: &Value) {
    println!(
        "{}",
        trf!(
            "起動しました: run {}（セッション {}）",
            "Launched: run {} (session {})",
            s(&v["runId"]),
            s(&v["sessionId"])
        )
    );
    note(v);
}

fn print_interrupted(v: &Value) {
    table(
        &[
            "RUN",
            tr!("セッション", "Session"),
            tr!("名前", "Name"),
            "CLI",
            tr!("再開", "Resumable"),
        ],
        v.as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                vec![
                    s(&r["runId"]),
                    s(&r["sessionId"]),
                    s(&r["label"]),
                    s(&r["adapter"]),
                    match r["reason"].as_str() {
                        Some(why) => why.to_string(),
                        None => tr!("できる", "yes").into(),
                    },
                ]
            })
            .collect(),
    );
}

fn print_resumed(v: &Value) {
    for r in v["resumed"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "再開しました: {}（run {}）",
                "Resumed: {} (run {})",
                s(&r["label"]),
                s(&r["runId"])
            )
        );
    }
    for r in v["skipped"].as_array().into_iter().flatten() {
        println!(
            "{}",
            trf!(
                "再開していません: {}（{}）",
                "Not resumed: {} ({})",
                s(&r["label"]),
                s(&r["reason"])
            )
        );
    }
    note(v);
}

fn print_renamed(v: &Value) {
    match v["title"].as_str() {
        Some(t) => println!("{}", trf!("名前を「{t}」にしました", "Renamed to “{t}”")),
        None => println!("{}", tr!("名前を外しました", "Removed the name")),
    }
}

fn print_sent(v: &Value) {
    println!(
        "{}",
        trf!(
            "送信しました（{}文字）",
            "Sent ({} characters)",
            s(&v["chars"])
        )
    );
    if v["wait"].is_object() {
        print_waited(&v["wait"]);
    }
    note(v);
}

fn print_stopped(v: &Value) {
    println!(
        "{}",
        trf!(
            "停止を指示しました: {}（{}）",
            "Stop requested: {} ({})",
            s(&v["runId"]),
            s(&v["mode"])
        )
    );
}

fn print_waited(v: &Value) {
    let what = match v["reached"].as_str() {
        Some("exited") => tr!("終了", "Exited"),
        _ => tr!("応答終了", "Response finished"),
    };
    println!(
        "{}",
        trf!(
            "{what}になりました（{:.1}秒）",
            "{what} ({:.1}s)",
            v["waitedSec"].as_f64().unwrap_or(0.0)
        )
    );
}

fn print_tail(v: &Value) {
    if v["available"] != json!(true) {
        println!(
            "{}",
            trf!(
                "会話ログを読めません: {}",
                "Can't read the conversation log: {}",
                s(&v["reason"])
            )
        );
        return;
    }
    if v["omitted"].as_u64().unwrap_or(0) > 0 {
        println!(
            "{}",
            trf!(
                "（前の{}件を省略）",
                "({} earlier items omitted)",
                s(&v["omitted"])
            )
        );
    }
    for i in v["items"].as_array().into_iter().flatten() {
        let label = match i["kind"].as_str() {
            Some("user") => tr!("依頼", "Request"),
            Some("assistant") => tr!("応答", "Response"),
            Some("tool") => tr!("ツール", "Tool"),
            _ => tr!("システム", "System"),
        };
        println!("[{label}] {}", i["text"].as_str().unwrap_or(""));
    }
}

fn print_attention(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            vec![
                s(&a["id"]),
                s(&a["runId"]),
                s(&a["kind"]),
                s(&a["summary"]),
                s(&a["taskTitle"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            "RUN",
            tr!("種類", "Kind"),
            tr!("内容", "Content"),
            tr!("タスク", "Task"),
        ],
        rows,
    );
}

fn print_screen(v: &Value) {
    println!(
        "{}",
        trf!("画面: {} {}", "Screen: {} {}", s(&v["screen"]), s(&v["id"]))
    );
    if let Some(d) = v["dialog"].as_str() {
        println!("{}", trf!("ダイアログ: {d}", "Dialog: {d}"));
    }
    for t in v["tabs"].as_array().into_iter().flatten() {
        let on = if t["active"] == true { "*" } else { " " };
        for p in t["panes"].as_array().into_iter().flatten() {
            let f = if p["focused"] == true { "*" } else { " " };
            println!(
                "{}",
                trf!(
                    "{on} タブ{} {f} {}  {}  {}",
                    "{on} tab {} {f} {}  {}  {}",
                    t["index"],
                    s(&p["id"]),
                    s(&p["kind"]),
                    s(&p["label"])
                )
            );
        }
    }
}

fn print_screen_done(v: &Value) {
    println!("{}", s(&v["done"]));
}

fn print_opened(v: &Value) {
    println!(
        "{}",
        trf!(
            "ワークスペースで開きました: {}",
            "Opened in the workspace: {}",
            s(&v["runId"])
        )
    );
}

fn print_arranged(v: &Value) {
    println!(
        "{}",
        trf!("並べ方を {} にしました", "Arranged as {}", s(&v["arrange"]))
    );
}

fn metric(card: &Value, unit: &str) -> String {
    let value = match card["value"].as_f64() {
        Some(x) if unit == "USD" => format!("${x:.2}"),
        Some(x) => format!("{}", x.round() as i64),
        None => tr!("未取得", "Not available").into(),
    };
    trf!(
        "{value}（{}・{}）",
        "{value} ({}, {})",
        s(&card["status"]),
        s(&card["coverage"])
    )
}

fn print_usage(v: &Value) {
    let k = &v["kpis"];
    kv(&[
        (
            tr!("期間", "Period"),
            trf!(
                "{}〜{}（{}）",
                "{} – {} ({})",
                s(&v["range"]["from"]),
                s(&v["range"]["to"]),
                s(&v["range"]["timezone"])
            ),
        ),
        (tr!("稼働中", "Running"), metric(&k["liveRuns"], "count")),
        (
            tr!("対応待ち", "Needs attention"),
            metric(&k["attention"], "count"),
        ),
        (
            tr!("トークン（実測）", "Tokens (measured)"),
            metric(&k["tokens"], "tokens"),
        ),
        (
            tr!("推定費用（CLI報告）", "Estimated cost (reported by CLI)"),
            metric(&k["cost"], "USD"),
        ),
    ]);
    println!(
        "{}",
        tr!(
            "※ 推定費用は確定請求ではありません。利用枠はアカウント全体の値です（--json で詳細）",
            "Note: the estimated cost is not a final bill. Usage limits are for the whole account (--json for details)"
        )
    );
}

fn print_issues(v: &Value) {
    let rows = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            vec![
                s(&i["key"]),
                s(&i["title"]),
                s(&i["state"]),
                i["assignees"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
                time(&i["updatedAt"]),
            ]
        })
        .collect();
    table(
        &[
            tr!("キー", "Key"),
            tr!("題名", "Title"),
            tr!("状態", "Status"),
            tr!("担当", "Assignee"),
            tr!("更新", "Updated"),
        ],
        rows,
    );
}

fn print_issue(v: &Value) {
    let i = &v["issue"];
    kv(&[
        (tr!("キー", "Key"), s(&i["key"])),
        (tr!("題名", "Title"), s(&i["title"])),
        (tr!("状態", "Status"), s(&i["state"])),
        ("URL", s(&i["url"])),
    ]);
    if let Some(b) = i["body"].as_str() {
        println!("\n{b}");
    }
}

fn proposal_status(v: &Value) -> String {
    match v.as_str().unwrap_or("") {
        "pending" => tr!("確認待ち", "Pending"),
        "applied" => tr!("反映済み", "Applied"),
        "rejected" => tr!("却下", "Rejected"),
        "handed_off" => tr!("画面で編集", "Edited on screen"),
        "failed" => tr!("失敗", "Failed"),
        "expired" => tr!("期限切れ", "Expired"),
        other => other,
    }
    .to_string()
}

fn print_proposals(v: &Value) {
    let rows = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            vec![
                s(&p["id"]),
                proposal_status(&p["status"]),
                s(&p["title"]),
                time(&p["createdAt"]),
            ]
        })
        .collect();
    table(
        &[
            "ID",
            tr!("状態", "Status"),
            tr!("内容", "Content"),
            tr!("作成", "Created"),
        ],
        rows,
    );
}

fn print_proposal(v: &Value) {
    kv(&[
        ("ID", s(&v["id"])),
        (tr!("状態", "Status"), proposal_status(&v["status"])),
        (tr!("内容", "Content"), s(&v["title"])),
        (tr!("メッセージ", "Message"), s(&v["message"])),
    ]);
    if v["result"].is_object() {
        let r = &v["result"];
        kv(&[
            (tr!("タスク", "Task"), s(&r["taskId"])),
            (tr!("作業フォルダ", "Working folder"), s(&r["unitId"])),
            (tr!("セッション（run）", "Session (run)"), s(&r["runId"])),
            (tr!("メモリ", "Memory"), s(&r["knowledgeId"])),
        ]);
    }
    if v["status"] == "pending" {
        println!(
            "{}",
            tr!(
                "yoke の画面（アシスタントのパネル）で確認を待っています。",
                "Waiting for review on the yoke screen (the assistant panel)."
            )
        );
    }
    note(v);
}
