use super::*;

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
pub(super) struct Cli {
    #[arg(help = tr_raw!("結果を JSON（{\"ok\":true,\"data\":…} / {\"ok\":false,\"error\":…}）で出力する（AI・スクリプト向け）", "Print the result as JSON ({\"ok\":true,\"data\":…} / {\"ok\":false,\"error\":…}), for AIs and scripts"))]
    #[arg(long, global = true)]
    pub(super) json: bool,
    #[command(subcommand)]
    pub(super) cmd: Cmd,
}

#[derive(Subcommand)]
pub(super) enum Cmd {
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
    #[command(about = tr!("プレイブック（作業の進め方の型：工程・終わりの条件。読むだけ。作成・変更は画面で）", "Playbooks (how a piece of work proceeds: steps and done-when conditions. Read only; create and edit them in the app)"))]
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
    #[command(about = tr!("任された作業（yoke が起動したまとめ役・担当のセッションからだけ使う。結果は JSON）", "Handed-off work (only from lead and worker sessions started by yoke; prints JSON)"))]
    #[command(subcommand)]
    Execution(ExecutionCmd),
}

// 更新に付けるもの
#[derive(Args)]
pub(super) struct ExecutionWrite {
    #[arg(help = tr!("get で読んだ revision", "The revision read with get"))]
    #[arg(long)]
    pub(super) revision: i64,
    #[arg(help = tr!("任された作業の ID（省略時はこのセッションのもの）", "Handed-off work ID (defaults to this session's)"))]
    #[arg(long)]
    pub(super) id: Option<String>,
    #[arg(help = tr!("要求の ID（省略時は操作と版から作る。同じコマンドの再実行は二重に実行されない）", "Request ID (derived from the operation and revision by default, so rerunning the same command isn't applied twice)"))]
    #[arg(long)]
    pub(super) request: Option<String>,
}

// JSON の渡し方
#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct ExecutionBody {
    #[arg(help = tr!("内容の JSON", "The content as JSON"))]
    #[arg(long)]
    pub(super) body: Option<String>,
    #[arg(help = tr!("内容の JSON のファイル（- で標準入力）", "A JSON file with the content (- for stdin)"))]
    #[arg(long)]
    pub(super) file: Option<PathBuf>,
}

#[derive(Subcommand)]
pub(super) enum ExecutionCmd {
    #[command(about = tr!("今の状態と、次にできること（担当には自分の工程だけ）", "The current state and what can be done next (workers see only their step)"))]
    Get {
        #[arg(help = tr!("任された作業の ID（省略時はこのセッションのもの）", "Handed-off work ID (defaults to this session's)"))]
        id: Option<String>,
    },
    #[command(about = tr!("状態が変わるまで待つ", "Wait until the state changes"))]
    Wait {
        #[arg(help = tr!("この lastSeq より後の変化を待つ", "Wait for changes after this lastSeq"))]
        #[arg(long)]
        after: i64,
        #[arg(help = tr!("秒（600 まで）", "Seconds (up to 600)"))]
        #[arg(long, default_value_t = 90)]
        timeout: u64,
        #[arg(long)]
        id: Option<String>,
    },
    #[command(about = tr!("資料か成果物を読む", "Read a reference or deliverable"))]
    Read {
        #[arg(help = tr!("資料の ID（目次にあるもの）", "Reference ID (from the index)"))]
        #[arg(
            long,
            conflicts_with = "artifact",
            required_unless_present = "artifact"
        )]
        asset: Option<String>,
        #[arg(help = tr!("成果物の ID（工程の ID）", "Deliverable ID (the step ID)"))]
        #[arg(long, requires = "version")]
        artifact: Option<String>,
        #[arg(help = tr!("成果物の版", "Deliverable version"))]
        #[arg(long)]
        version: Option<i64>,
        #[arg(long)]
        id: Option<String>,
    },
    #[command(about = tr!("仕様と計画を出す（親）", "Submit the spec and plan (parent)"))]
    Propose {
        #[command(flatten)]
        w: ExecutionWrite,
        #[command(flatten)]
        body: ExecutionBody,
    },
    #[command(about = tr!("工程を担当に任せる（親。yoke の画面で確認が出ることがある）", "Delegate a step to a worker (parent; may ask for confirmation on the yoke screen)"))]
    Delegate {
        #[command(flatten)]
        w: ExecutionWrite,
        #[arg(help = tr!("計画の版", "Plan version"))]
        #[arg(long)]
        plan: i64,
        #[arg(help = tr!("工程の ID", "Step ID"))]
        #[arg(long)]
        step: String,
        #[arg(long, help = tr!("同じ担当が合格後に続ける工程ID（順に指定）", "Next step ID for this worker after passing (repeat in order)"))]
        then: Vec<String>,
    },
    #[command(about = tr!("任意の工程を省く（親）", "Skip an optional step (parent)"))]
    Skip {
        #[command(flatten)]
        w: ExecutionWrite,
        #[arg(long)]
        plan: i64,
        #[arg(long)]
        step: String,
        #[arg(long)]
        reason: String,
        #[arg(long, requires = "version", help = tr!("検証結果を再利用する前工程の成果物ID", "Upstream deliverable ID whose checks are reused"))]
        reuse: Option<String>,
        #[arg(long, requires = "reuse", help = tr!("確認した成果物の版", "Version of the deliverable inspected"))]
        version: Option<i64>,
    },
    #[command(about = tr!("完了を申告する（親。完了にするかは yoke が判定する）", "Claim completion (parent; yoke decides whether it is complete)"))]
    Complete {
        #[command(flatten)]
        w: ExecutionWrite,
        #[arg(long)]
        plan: i64,
        #[arg(help = tr!("依頼に対する結果", "The result for the request"))]
        #[arg(long)]
        summary: String,
        #[arg(help = tr!("残る制約（繰り返し指定できる）", "A remaining limitation (repeatable)"))]
        #[arg(long = "limitation")]
        limitations: Vec<String>,
    },
    #[command(about = tr!("工程の結果を出す（担当）", "Submit a step's result (worker)"))]
    Submit {
        #[command(flatten)]
        w: ExecutionWrite,
        #[arg(long)]
        plan: i64,
        #[arg(long)]
        step: String,
        #[arg(help = tr!("試行の ID（get の attempt.id）", "Attempt ID (attempt.id from get)"))]
        #[arg(long)]
        attempt: String,
        #[command(flatten)]
        body: ExecutionBody,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum IssueSource {
    Github,
    Backlog,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum IssueState {
    Open,
    Closed,
    All,
}

#[derive(Subcommand)]
pub(super) enum IssueCmd {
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
pub(super) enum ProposeCmd {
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
pub(super) enum ProposalStatus {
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
pub(super) enum ProposalCmd {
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
pub(super) enum AgentCmd {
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
pub(super) enum ProjectCmd {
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
pub(super) enum ShellCmd {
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
pub(super) enum EditorCmd {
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
pub(super) enum AppKind {
    Editor,
    Terminal,
    Finder,
}

#[derive(Subcommand)]
pub(super) enum AppCmd {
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
pub(super) enum DiffKind {
    Unstaged,
    Staged,
    Untracked,
    #[value(help = tr!("基準のコミットから", "Since the base commit"))]
    Base,
}

#[derive(Subcommand)]
pub(super) enum GitCmd {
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
pub(super) enum MainTestCmd {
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
pub(super) enum UnitCmd {
    List {
        #[arg(long)]
        project: String,
    },
    Get {
        id: String,
    },
}

#[derive(Subcommand)]
pub(super) enum WorktreeCmd {
    List {
        #[arg(long)]
        project: String,
    },
}

#[derive(Subcommand)]
pub(super) enum TaskCmd {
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
pub(super) enum SettingsCmd {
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
pub(super) enum SkillCmd {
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
pub(super) enum SkillKindArg {
    #[value(help = tr!("yokeで作成（原本はyokeの中）", "Created in yoke (the original lives in yoke)"))]
    Managed,
    #[value(help = tr!("既存のフォルダ（登録したフォルダのファイルをそのまま参照）", "Existing folder (references files in the registered folder as they are)"))]
    Native,
    #[value(help = tr!("外部管理（claude.ai同期・管理者の配布。編集不可）", "Managed externally (claude.ai sync or an administrator; can't be edited)"))]
    Vendor,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum DeployTo {
    #[value(help = tr!("個人（全プロジェクト共通。~/.claude/skills・~/.agents/skills など）", "Personal (all projects; ~/.claude/skills, ~/.agents/skills, etc.)"))]
    Personal,
    #[value(help = tr!("プロジェクト（<プロジェクト>/.claude/skills・.agents/skills）", "Project (<project>/.claude/skills, .agents/skills)"))]
    Project,
}

#[derive(Args)]
pub(super) struct DeployArgs {
    #[arg(help = tr!("スキルのIDか名前", "Skill ID or name"))]
    pub(super) skill: String,
    #[arg(long, value_enum)]
    pub(super) cli: CliKind,
    #[arg(long, value_enum)]
    pub(super) to: DeployTo,
    #[arg(help = tr!("プロジェクトID（--to project のとき）", "Project ID (with --to project)"))]
    #[arg(long)]
    pub(super) project: Option<String>,
}

#[derive(Args)]
pub(super) struct DeployArgsOpt {
    pub(super) skill: Option<String>,
    #[arg(long, value_enum)]
    pub(super) cli: Option<CliKind>,
    #[arg(long, value_enum)]
    pub(super) to: Option<DeployTo>,
    #[arg(long)]
    pub(super) project: Option<String>,
}

#[derive(Args)]
pub(super) struct ToggleArgs {
    #[arg(help = tr!("スキルのIDか名前", "Skill ID or name"))]
    pub(super) skill: String,
    #[arg(long, value_enum)]
    pub(super) cli: CliKind,
    #[arg(help = tr!("有効にする", "Enable"))]
    #[arg(long, conflicts_with = "disable", required_unless_present = "disable")]
    pub(super) enable: bool,
    #[arg(help = tr!("無効にする", "Disable"))]
    #[arg(long)]
    pub(super) disable: bool,
    #[arg(help = tr!("Claude Code でプロジェクトの設定（.claude/settings.local.json）を変えるときのプロジェクトID。省略時は個人の設定", "Project ID to change the project's settings (.claude/settings.local.json) for Claude Code. Defaults to personal settings"))]
    #[arg(long)]
    pub(super) project: Option<String>,
}

#[derive(Args)]
pub(super) struct ToggleArgsOpt {
    pub(super) skill: Option<String>,
    #[arg(long, value_enum)]
    pub(super) cli: Option<CliKind>,
    #[arg(long, conflicts_with = "disable")]
    pub(super) enable: bool,
    #[arg(long)]
    pub(super) disable: bool,
    #[arg(long)]
    pub(super) project: Option<String>,
}

#[derive(Subcommand)]
pub(super) enum SkillSourceCmd {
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
pub(super) enum SkillFileCmd {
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
pub(super) enum ToolKindArg {
    Script,
    Openapi,
    Other,
}

#[derive(Subcommand)]
pub(super) enum ContextCmd {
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
pub(super) enum BookmarkCmd {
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
pub(super) enum PlaybookCmd {
    List {
        #[arg(help = tr!("名前・使う場面・工程で探す", "Search by name, use-when text, or steps"))]
        #[arg(long)]
        query: Option<String>,
        #[arg(help = tr!("アーカイブしたものも出す", "Include archived ones"))]
        #[arg(long)]
        archived: bool,
    },
    #[command(about = tr!("詳細（工程と終わりの条件）。プレイブックはIDか名前で指す", "Details (steps and done-when conditions). Refer to playbooks by ID or name"))]
    Get { playbook: String },
}

#[derive(Subcommand)]
pub(super) enum ToolCmd {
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
pub(super) enum KnowledgeKind {
    Memory,
    Rule,
}

#[derive(Subcommand)]
pub(super) enum KnowledgeCmd {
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
pub(super) enum CliKind {
    #[value(name = "claude_code")]
    ClaudeCode,
    Codex,
}

#[derive(Args)]
pub(super) struct PlanArgs {
    #[arg(help = tr!("タスクID", "Task ID"))]
    #[arg(long)]
    pub(super) task: Option<String>,
    #[arg(help = tr!("エージェントの名前かID", "Agent name or ID"))]
    #[arg(long)]
    pub(super) agent: Option<String>,
    #[arg(help = tr!("CLI（エージェントを指定しないとき）", "CLI (when no agent is given)"))]
    #[arg(long, value_enum)]
    pub(super) cli: Option<CliKind>,
    #[arg(help = tr!("作業フォルダ: project / repo:<名前> / worktree:<ID> / unit:<ID>（省略時は project）", "Working folder: project / repo:<name> / worktree:<ID> / unit:<ID> (defaults to project)"))]
    #[arg(long)]
    pub(super) workspace: Option<String>,
    #[arg(help = tr!("タスクの目的を最初のメッセージとして渡す", "Pass the task's request as the first message"))]
    #[arg(long)]
    pub(super) prompt: bool,
    #[arg(help = tr!("セッションの名前（省略時はエージェント名）", "Session name (defaults to the agent name)"))]
    #[arg(long)]
    pub(super) name: Option<String>,
    #[arg(help = tr!("モデル（例: sonnet、opus。\"\" でCLIの既定。省略時はタスク・エージェント・設定の順。DEC-20261205-task-agent-model-mode）", "Model (e.g. sonnet, opus; \"\" for the CLI default. Defaults to the task's, then the agent's, then Settings. DEC-20261205-task-agent-model-mode)"))]
    #[arg(long)]
    pub(super) model: Option<String>,
    #[arg(help = tr!("権限モード: default・acceptEdits・plan・auto（省略時はタスクの設定。Claude Code のみ）", "Permission mode: default, acceptEdits, plan, auto (defaults to the task's setting; Claude Code only)"))]
    #[arg(long)]
    pub(super) mode: Option<String>,
    #[arg(help = tr!("推論の労力: low・medium・high・xhigh・max（省略時はタスクの設定。Claude Code のみ。DEC-20261218-reasoning-effort）", "Reasoning effort: low, medium, high, xhigh, max (defaults to the task's setting; Claude Code only. DEC-20261218-reasoning-effort)"))]
    #[arg(long)]
    pub(super) effort: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum StopKind {
    Interrupt,
    Graceful,
    Force,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Until {
    #[value(name = "response_finished")]
    ResponseFinished,
    Exited,
}

#[derive(Subcommand)]
pub(super) enum SessionCmd {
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
pub(super) enum AttentionCmd {
    List,
}

#[derive(Subcommand)]
pub(super) enum UsageCmd {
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
pub(super) enum Arrange {
    Tab,
    Auto,
    Row,
    Col,
}

#[derive(Subcommand)]
pub(super) enum WorkspaceCmd {
    #[command(about = tr!("セッションをワークスペースで開く", "Open a session in the workspace"))]
    Open { run_id: String },
    #[command(about = tr!("タブの並べ方", "How tabs are arranged"))]
    Arrange {
        #[arg(value_enum)]
        arrange: Arrange,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum ScreenName {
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
pub(super) enum ProjectTab {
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
pub(super) enum Where {
    #[value(help = tr!("表示中ならそこへ移る", "Go there if it is already shown"))]
    Auto,
    Tab,
    #[value(help = tr!("右に分割", "Split right"))]
    Row,
    #[value(help = tr!("下に分割", "Split down"))]
    Col,
}

pub(super) fn value_name<T: ValueEnum>(v: T) -> String {
    v.to_possible_value()
        .map(|p| p.get_name().to_string())
        .unwrap_or_default()
}

#[derive(Subcommand)]
pub(super) enum ScreenCmd {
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

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// 親と担当に渡す指示に書いたコマンドとオプションが、実際にある
    #[test]
    fn managed_guides_name_existing_commands() {
        for guide in [
            include_str!("../../yoke-core/assets/execution-parent.md"),
            include_str!("../../yoke-core/assets/execution-parent.en.md"),
            include_str!("../../yoke-core/assets/execution-worker.md"),
            include_str!("../../yoke-core/assets/execution-worker.en.md"),
        ] {
            let lines: Vec<&str> = guide
                .split('`')
                .filter_map(|c| c.strip_prefix("yoke-cli "))
                .filter(|c| !c.contains('…'))
                .collect();
            assert!(lines.len() >= 3);
            for line in lines {
                let mut cmd = Cli::command();
                let mut words = line.split_whitespace().peekable();
                while let Some(sub) = words.peek().and_then(|w| cmd.find_subcommand(w).cloned()) {
                    cmd = sub;
                    words.next();
                }
                assert!(!cmd.has_subcommands(), "ないコマンド: {line}");
                for flag in words.filter_map(|w| w.strip_prefix("--")) {
                    assert!(
                        cmd.get_arguments().any(|a| a.get_long() == Some(flag)),
                        "ないオプション: {line}"
                    );
                }
            }
        }
    }
}
