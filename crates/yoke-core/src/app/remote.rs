//! スマホの画面（DEC-20261224-phone-remote）：端末の登録と解除、端末に許す操作の一覧、変更の知らせ。
//!
//! 端末は承認に答えられる＝Mac でコマンドを実行できる。そのため：
//! - 使えるのは、人が Mac の画面で合言葉を出し、Mac の画面で許可した端末だけ（鍵はハッシュだけを保存する）
//! - 登録・許可・解除・オンオフの口は Tauri のコマンドだけ。スマホの口・yoke-cli・hook の受信口には作らない
//! - 端末ができる操作は `METHODS` にあるものだけ。端末への直接の入力・ファイル・Git・設定・エージェントの変更は載せない
//! - 動かす操作は、端末の名前つきで監査に残す（指示の本文は残さない）

use super::control::{Caller, audit_target};
use super::proposals::notes_of;
use super::push::{self, PushState};
use super::{Core, Mode, default_settings};
use crate::adapters::pty::StopMode;
use crate::adapters::remote::{Claim, Device, DeviceKey, RemoteHandler, RemoteServer};
use crate::adapters::{probe, tailscale};
use crate::domain::initial_prompt;
use crate::domain::remote::{self as rules, ClaimState, PairRequest, Pairing};
use crate::domain::tailscale::read_link;
use crate::error::{AppError, Result};
use crate::util::{new_id, now_str, random_token, sha256_hex, truncate};
use parking_lot::{Condvar, Mutex};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};
use yoke_i18n::{tr, trf};

pub(crate) const ENABLED_KEY: &str = "remoteEnabled";
pub(crate) const PORT_KEY: &str = "remotePort";
pub(crate) const PUBLIC_HOST_KEY: &str = "remotePublicHost";

const MAX_DEVICES: usize = 10;
const CHANGE_WAIT: Duration = Duration::from_secs(25);
/// 続けて起きた変更をまとめる間
const CHANGE_SETTLE: Duration = Duration::from_millis(150);
const CHANGE_KEEP: usize = 256;
/// 最後に使った時刻を書く間隔
const USED_EVERY: Duration = Duration::from_secs(60);
/// 一度に渡す会話の項目（通信と描画を軽くする。古いものは Mac で見る）
const ITEMS_MAX: usize = 120;
const SESSIONS_MAX: i64 = 60;

/// 画面のファイルを返す口（アプリに同梱したもの）。中身とMIME
pub type AssetSource = Arc<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

// ---- 変更の知らせ ----

struct ChangeLog {
    last: u64,
    items: VecDeque<(u64, String, Option<String>)>,
    closed: bool,
}

/// `Core::emit` の内容（種類とIDだけ）を、番号つきで少しの間覚えておく
pub(crate) struct Changes {
    /// 起動ごとに変わる。番号は起動し直すと1からになるため、これで見分ける
    epoch: String,
    log: Mutex<ChangeLog>,
    cv: Condvar,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            epoch: random_token()[..16].to_string(),
            log: Mutex::new(ChangeLog {
                last: 0,
                items: VecDeque::new(),
                closed: true,
            }),
            cv: Condvar::new(),
        }
    }
}

impl Changes {
    pub(crate) fn push(&self, entity: &str, id: Option<&str>) {
        let mut g = self.log.lock();
        g.last += 1;
        let n = g.last;
        g.items
            .push_back((n, entity.to_string(), id.map(str::to_string)));
        if g.items.len() > CHANGE_KEEP {
            g.items.pop_front();
        }
        self.cv.notify_all();
    }

    fn set_closed(&self, closed: bool) {
        self.log.lock().closed = closed;
        self.cv.notify_all();
    }

    /// since より後の変更。なければ timeout まで待つ。番号がつながらなければ reset（すべて取り直してもらう）
    fn wait(&self, epoch: &str, since: u64, timeout: Duration) -> Value {
        let deadline = Instant::now() + timeout;
        let mut g = self.log.lock();
        let gap = |g: &ChangeLog| {
            let first = g.items.front().map_or(g.last + 1, |c| c.0);
            epoch != self.epoch || since > g.last || since + 1 < first
        };
        let reset = |last: u64| json!({ "epoch": self.epoch, "cursor": last, "reset": true, "changes": [] });
        if gap(&g) {
            return reset(g.last);
        }
        while g.last == since && !g.closed {
            if self.cv.wait_until(&mut g, deadline).timed_out() {
                break;
            }
        }
        if g.last != since && !timeout.is_zero() {
            drop(g);
            std::thread::sleep(CHANGE_SETTLE);
            g = self.log.lock();
            if gap(&g) {
                return reset(g.last);
            }
        }
        let mut out: Vec<Value> = vec![];
        for (_, e, id) in g.items.iter().filter(|c| c.0 > since) {
            let v = json!({ "entity": e, "id": id });
            if !out.contains(&v) {
                out.push(v);
            }
        }
        json!({ "epoch": self.epoch, "cursor": g.last, "reset": false, "changes": out })
    }
}

#[derive(Default)]
pub(crate) struct RemoteState {
    server: Mutex<Option<RemoteServer>>,
    assets: OnceLock<AssetSource>,
    error: Mutex<Option<String>>,
    pairing: Mutex<Pairing>,
    pub(crate) changes: Changes,
    used: Mutex<HashMap<String, Instant>>,
    /// 端末に見せた新しい作業の内容（開始はこの中からだけ。1回使うと消える）
    works: Mutex<HashMap<String, WorkShown>>,
    /// スマホへの通知（DEC-20261226-phone-alerts）
    pub(crate) push: PushState,
}

struct WorkShown {
    payload: Value,
    preview: Value,
    at: Instant,
}

/// 見せた内容で始められる時間と、覚えておく数
const WORK_TTL: Duration = Duration::from_secs(15 * 60);
const WORK_KEEP: usize = 20;

// ---- 端末に許す操作 ----

struct Method {
    name: &'static str,
    /// 動かす操作（監査に残す）
    act: bool,
    call: Call,
}

enum Call {
    Any(fn(&Core, &Value) -> Result<Value>),
    /// 呼んだ端末自身のこと（どの端末かは鍵で決まる。引数では選べない）
    Own(fn(&Core, &Device, &Value) -> Result<Value>),
}

const fn read(name: &'static str, call: fn(&Core, &Value) -> Result<Value>) -> Method {
    Method {
        name,
        act: false,
        call: Call::Any(call),
    }
}

const fn act(name: &'static str, call: fn(&Core, &Value) -> Result<Value>) -> Method {
    Method {
        name,
        act: true,
        call: Call::Any(call),
    }
}

const fn own(
    name: &'static str,
    act: bool,
    call: fn(&Core, &Device, &Value) -> Result<Value>,
) -> Method {
    Method {
        name,
        act,
        call: Call::Own(call),
    }
}

/// 端末に許す操作のすべて。名前と引数は Tauri のコマンドに合わせる（画面の部品を共用するため）
static METHODS: &[Method] = &[
    read("app_info", app_info),
    read("session_list", session_list),
    read("attention_list", attention_list),
    read("session_now", session_now),
    read("conversation_read", conversation_read),
    read("approval_pending", approval_pending),
    read("project_list", project_list),
    read("project_repo_branches", project_repo_branches),
    read("profile_list", profile_list),
    read("work_preview", work_preview),
    act("work_start", work_start),
    act("session_send_prompt", session_send_prompt),
    act("session_stop", session_stop),
    act("approval_answer", approval_answer),
    own("push_state", false, push::push_state),
    own("push_on", true, push::push_on),
    own("push_off", true, push::push_off),
];

fn req_str<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    p[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::validation(trf!("{key} を指定してください", "Specify {key}")))
}

/// エージェントのセッションだけ（シェル・エディタのペインのIDは記録にないため、ここで断る）
fn run_arg<'a>(c: &Core, p: &'a Value) -> Result<&'a str> {
    let run = req_str(p, "runId")?;
    c.run_ctx(run)?;
    Ok(run)
}

/// 決めた項目だけを写す（起動の引数・PID・作業フォルダのパスなどは渡さない）
fn pick(v: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .map(|k| (k.to_string(), v.get(*k).cloned().unwrap_or(Value::Null)))
            .collect(),
    )
}

fn app_info(c: &Core, _: &Value) -> Result<Value> {
    Ok(json!({
        "mode": c.mode, "version": c.app_version, "lang": yoke_i18n::lang().code(),
        "epoch": c.remote.changes.epoch, "cursor": c.remote.changes.log.lock().last,
    }))
}

fn session_list(c: &Core, p: &Value) -> Result<Value> {
    let filter = match p["runId"].as_str() {
        Some(r) => json!({ "runId": r }),
        None => json!({ "hideArchived": true, "limit": SESSIONS_MAX }),
    };
    let rows = c.session_list(&filter)?;
    Ok(rows
        .iter()
        .map(|r| {
            pick(
                r,
                &[
                    "runId",
                    "taskId",
                    "adapter",
                    "processState",
                    "activityState",
                    "activityUpdatedAt",
                    "startedAt",
                    "endedAt",
                    "failureMessage",
                    "sessionTitle",
                    "taskTitle",
                    "projectName",
                    "agentName",
                    "branch",
                    "openApprovals",
                    "openAttention",
                    "attached",
                    "features",
                ],
            )
        })
        .collect())
}

pub(super) fn attention_list(c: &Core, _: &Value) -> Result<Value> {
    let rows = c.attention_list(false)?;
    Ok(rows
        .iter()
        .map(|r| {
            let mut v = pick(r, &["id", "runId", "kind", "summary", "createdAt"]);
            // 質問・計画は、ツールの名前ではなく、聞かれていることを出す
            let ask = r["runId"]
                .as_str()
                .zip(r["nativeRequestId"].as_str())
                .and_then(|(run, id)| c.approval_ask(run, id));
            v["asks"] = json!(ask.as_ref().map(|a| a.0));
            if let Some((_, text)) = ask {
                v["summary"] = json!(text);
            }
            v
        })
        .collect())
}

/// 稼働中のセッションが今していること（DEC-20261202-live-activity-in-overview）と、計画の今・残り（DEC-20261212-live-work-plan）。どちらも取れないものは null。
/// 計画のファイルの場所・会話ログの版・サブエージェントは渡さない（DEC-20261226-phone-fewer-taps）
fn session_now(c: &Core, _: &Value) -> Result<Value> {
    let now = c.session_now()?;
    Ok(Value::Object(
        c.live_plans()?
            .into_iter()
            .map(|(run, plan)| {
                let step = now[&run]["step"].clone();
                let plan =
                    plan.map(|p| json!({ "now": p.now, "next": p.next, "done": p.done.len() }));
                (run, json!({ "step": step, "plan": plan }))
            })
            .collect(),
    ))
}

fn conversation_read(c: &Core, p: &Value) -> Result<Value> {
    let mut v = c.conversation_read(run_arg(c, p)?, p["knownRev"].as_u64())?;
    if let Some(items) = v["items"].as_array_mut() {
        let cut = items.len().saturating_sub(ITEMS_MAX);
        items.drain(..cut);
        v["omitted"] = json!(v["omitted"].as_u64().unwrap_or(0) + cut as u64);
    }
    Ok(pick(
        &v,
        &[
            "available",
            "reason",
            "rev",
            "unchanged",
            "items",
            "omitted",
            "olderSkipped",
        ],
    ))
}

fn approval_pending(c: &Core, p: &Value) -> Result<Value> {
    Ok(json!(c.approval_pending(run_arg(c, p)?)))
}

fn session_send_prompt(c: &Core, p: &Value) -> Result<Value> {
    let run = run_arg(c, p)?;
    let text = req_str(p, "text")?;
    // 承認待ちを観測できない CLI（Codex）では、送った Enter が承認になりうる
    if !c.run_features_of(run)?.send_prompt {
        return Err(AppError::unsupported(tr!(
            "このCLIは承認待ちを確かめられないため、スマホから送れません。Mac で送ってください",
            "yoke can't tell whether this CLI is waiting for approval, so you can't send from the phone. Send it on the Mac"
        )));
    }
    if text.trim_start().starts_with('!') {
        return Err(AppError::validation(tr!(
            "「!」で始まるシェルのコマンドはスマホから送れません",
            "Shell commands starting with “!” can't be sent from the phone"
        )));
    }
    if let Some(cmd) = c.slash_needs_terminal(run, text) {
        return Err(AppError::validation(trf!(
            "/{cmd} は端末に画面を開くため、スマホから送れません。Mac で使ってください",
            "/{cmd} opens a screen in the terminal, so it can't be sent from the phone. Use it on the Mac"
        )));
    }
    c.session_send_prompt(run, text)
}

fn session_stop(c: &Core, p: &Value) -> Result<Value> {
    let run = run_arg(c, p)?;
    let mode = match req_str(p, "mode")? {
        "interrupt" => StopMode::Interrupt,
        "graceful" => StopMode::Graceful,
        _ => {
            return Err(AppError::validation(tr!(
                "止め方は interrupt・graceful のどちらかです",
                "mode must be interrupt or graceful"
            )));
        }
    };
    c.session_stop(run, mode)
}

fn approval_answer(c: &Core, p: &Value) -> Result<Value> {
    let run = run_arg(c, p)?;
    let answer = serde_json::from_value(p["answer"].clone())
        .map_err(|_| AppError::validation(tr!("答えの形式が不正です", "Invalid answer format")))?;
    c.approval_answer(run, req_str(p, "id")?, answer)
}

// ---- 新しい作業 ----

fn project_list(c: &Core, _: &Value) -> Result<Value> {
    let rows = c.project_list(false)?;
    Ok(rows
        .iter()
        .map(|p| {
            let mut v = pick(p, &["id", "displayName", "liveRuns", "defaultProfileId"]);
            v["repos"] = p["repos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| pick(r, &["repo", "exists"]))
                .collect();
            v["homeUnit"] = match &p["homeUnit"] {
                Value::Null => Value::Null,
                u => pick(u, &["slug", "branchSummary", "exists"]),
            };
            v
        })
        .collect())
}

/// ブランチの名前だけ（新しい名前が、あるものとぶつからないようにするため）
fn project_repo_branches(c: &Core, p: &Value) -> Result<Value> {
    let v = c.project_repo_branches(req_str(p, "projectId")?, req_str(p, "repo")?)?;
    Ok(pick(&v, &["local", "remote", "defaultBase"]))
}

/// エージェントの名前（設定の中身は渡さない）
fn profile_list(c: &Core, _: &Value) -> Result<Value> {
    let rows = c.profile_list()?;
    Ok(rows
        .iter()
        .map(|p| {
            let mut v = pick(p, &["id", "name"]);
            v["icon"] = p["config"]["icon"].clone();
            v["adapter"] = p["config"]["adapter"].clone();
            v
        })
        .collect())
}

/// 権限を緩めるエージェントなど、スマホからは始めない理由（Mac の画面で確かめてもらう）
fn work_blocked(preview: &Value) -> Vec<Value> {
    preview["agent"]["permissionNotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["severity"] != "info")
        .map(|n| n["message"].clone())
        .collect()
}

/// 始める前に見せる内容。スマホで選べるのは、プロジェクト・リポジトリ・頼むこと・エージェントまで。
fn work_preview(c: &Core, p: &Value) -> Result<Value> {
    if c.mode != Mode::Real {
        return Err(AppError::unsupported(tr!(
            "デモでは作業を始められません",
            "Work can't be started in demo mode"
        )));
    }
    let project_id = req_str(p, "projectId")?;
    let objective = req_str(p, "objective")?;
    // 起動の直前に必ず止まる依頼は、タスクと作業フォルダを作る前に断る
    if initial_prompt::looks_like_subcommand(&initial_prompt::clean_text(objective)) {
        return Err(AppError::validation(tr!(
            "英数字1語だけの依頼は、CLI のコマンドと間違われるため始められません。文にしてください",
            "A one-word request could be mistaken for a CLI command, so work can't start. Write it as a sentence"
        )));
    }
    let mut payload = json!({
        "projectId": project_id, "title": req_str(p, "title")?, "objective": objective,
        "agent": p["agent"].as_str(), "launch": true, "showChanges": false,
    });
    // 既定の作業フォルダがあればそこで、なければ新しい作業フォルダを作る（Mac の「新しい作業」と同じ。DEC-20261203-read-only-main-clone）
    if p["home"] == json!(true) {
        let unit = c.project_home_unit(project_id).ok_or_else(|| {
            AppError::conflict(tr!(
                "既定の作業フォルダがなくなっています。開き直してください",
                "The default working folder is gone. Reopen this screen"
            ))
        })?;
        payload["at"] = json!(format!("unit:{unit}"));
    } else {
        payload["branch"] = json!(req_str(p, "branch")?);
        payload["repos"] = p["repos"].clone();
    }
    let v = c.work_preview(&payload)?;
    let id = new_id("rwork");
    let mut out = pick(&v, &["title", "branch", "warnings"]);
    out["id"] = json!(id);
    out["projectName"] = v["project"]["name"].clone();
    out["place"] = match (&v["at"]["label"], &v["sharedUnit"]["slug"]) {
        (Value::Null, Value::Null) => v["slug"].clone(),
        (Value::Null, shared) => shared.clone(),
        (at, _) => at.clone(),
    };
    out["newFolder"] = json!(v["at"].is_null() && v["sharedUnit"].is_null());
    out["agent"] = match &v["agent"] {
        Value::Null => Value::Null,
        a => pick(a, &["name", "icon", "adapter", "model"]),
    };
    let blocked = work_blocked(&v);
    out["blocked"] = json!(blocked);
    if blocked.is_empty() {
        let mut works = c.remote.works.lock();
        works.retain(|_, w| w.at.elapsed() < WORK_TTL);
        if works.len() >= WORK_KEEP
            && let Some(old) = works
                .iter()
                .max_by_key(|(_, w)| w.at.elapsed())
                .map(|(k, _)| k.clone())
        {
            works.remove(&old);
        }
        works.insert(
            id,
            WorkShown {
                payload,
                preview: v,
                at: Instant::now(),
            },
        );
    }
    Ok(out)
}

/// 見せた内容のとおりに始める。同じ内容で2回は始めない（返事が届かずに押し直しても、2つ動かない）。
fn work_start(c: &Core, p: &Value) -> Result<Value> {
    let shown = c
        .remote
        .works
        .lock()
        .remove(req_str(p, "previewId")?)
        .filter(|w| w.at.elapsed() < WORK_TTL)
        .ok_or_else(|| {
            AppError::conflict(tr!(
                "もう始めたか、時間が切れています。一覧を確かめてください",
                "It has already started or expired. Check the list"
            ))
        })?;
    let fresh = c.work_preview(&shown.payload)?;
    let before = notes_of(&shown.preview);
    let mut added: Vec<String> = notes_of(&fresh).difference(&before).cloned().collect();
    added.extend(
        work_blocked(&fresh)
            .iter()
            .filter_map(|m| m.as_str().map(str::to_string)),
    );
    if !added.is_empty() {
        return Err(AppError::conflict(trf!(
            "見せた後に注意が増えたため、始めませんでした：{}",
            "Didn't start because there are new warnings: {}",
            added.join(" / ")
        )));
    }
    let r = c.work_run(&fresh, &Caller::Human)?;
    Ok(pick(
        &r,
        &["taskId", "runId", "launched", "launchBlockers", "warnings"],
    ))
}

// ---- 受信口とのつなぎ ----

struct RemoteBridge(Weak<Core>);

impl RemoteBridge {
    fn core(&self) -> Result<Arc<Core>> {
        self.0
            .upgrade()
            .ok_or_else(|| AppError::conflict(tr!("yoke を終了しています", "yoke is quitting")))
    }
}

impl RemoteHandler for RemoteBridge {
    fn public_host(&self) -> Option<String> {
        self.0.upgrade()?.remote_public_host()
    }
    fn asset(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let core = self.0.upgrade()?;
        let get = core.remote.assets.get()?.clone();
        drop(core);
        get(path)
    }
    fn pair(&self, code: &str, name: &str) -> Result<Value> {
        self.core()?.remote_pair_submit(code, name)
    }
    fn claim(&self, claim: &str) -> Result<Claim> {
        self.core()?.remote_pair_claim(claim)
    }
    fn authorize(&self, key: &DeviceKey) -> Option<Device> {
        self.0.upgrade()?.remote_authorize(key)
    }
    fn call(&self, device: &Device, method: &str, params: &Value) -> Result<Value> {
        self.core()?.remote_call(device, method, params)
    }
    fn changes(&self, epoch: &str, since: u64) -> Value {
        match self.0.upgrade() {
            Some(c) => c.remote.changes.wait(epoch, since, CHANGE_WAIT),
            None => Value::Null,
        }
    }
}

/// DB に置くのは、2つを合わせたハッシュだけ
fn key_hash(k: &DeviceKey) -> String {
    sha256_hex(format!("{}.{}", k.cookie, k.page).as_bytes())
}

/// 復元の前に控えた、端末の登録とスマホの設定
pub(crate) struct RemoteKeep {
    devices: Vec<[Option<String>; 7]>,
    settings: Vec<(&'static str, Value)>,
}

impl Core {
    /// アプリの起動後（データを切り替えたら、前のデータを閉じた後）に呼ぶ。設定がオンなら待ち受けを始める。
    pub fn remote_start(&self, assets: AssetSource) {
        let _ = self.remote.assets.set(assets);
        self.remote_sync();
    }

    fn remote_public_host(&self) -> Option<String> {
        self.setting(PUBLIC_HOST_KEY)
            .and_then(|v| v.as_str().and_then(rules::normalize_public_host))
    }

    fn remote_port(&self) -> u16 {
        self.setting(PORT_KEY)
            .and_then(|v| v.as_u64())
            .and_then(|n| u16::try_from(n).ok())
            .unwrap_or(rules::DEFAULT_PORT)
    }

    /// 設定に合わせて待ち受けを始める・止める。始められない理由は remote_status で画面に出す。
    pub(crate) fn remote_sync(&self) {
        // まだ画面のファイルの口がない（テスト・起動の途中）
        if self.remote.assets.get().is_none() {
            return;
        }
        let want = self
            .setting_bool(ENABLED_KEY, false)
            .then(|| self.remote_port());
        let mut srv = self.remote.server.lock();
        if srv.as_ref().map(|s| s.port) == want {
            self.remote.error.lock().take();
            return;
        }
        self.remote_close(&mut srv);
        let mut error = None;
        if let Some(port) = want {
            match self.remote_listen(port) {
                Ok(s) => {
                    self.remote.changes.set_closed(false);
                    *srv = Some(s);
                }
                Err(e) => {
                    log::error!("remote receiver failed to start: {e}");
                    error = Some(trf!(
                        "ポート {port} で待ち受けられません（{e}）。ほかのアプリが使っていれば、番号を変えてください",
                        "Can't listen on port {port} ({e}). If another app uses it, change the number"
                    ));
                }
            }
        }
        *self.remote.error.lock() = error;
        drop(srv);
        self.emit("remote", None);
    }

    fn remote_listen(&self, port: u16) -> std::io::Result<RemoteServer> {
        let weak = self.try_arc().map(|a| Arc::downgrade(&a));
        let bridge = Arc::new(RemoteBridge(weak.unwrap_or_default()));
        // 直前に止めた自分の待ち受けが閉じきるまで、少しだけ待つ
        let mut left = 10;
        loop {
            match RemoteServer::start(port, bridge.clone()) {
                Err(_) if left > 0 => {
                    left -= 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                r => return r,
            }
        }
    }

    fn remote_close(&self, srv: &mut Option<RemoteServer>) {
        self.remote.pairing.lock().cancel();
        self.remote.changes.set_closed(true);
        if let Some(s) = srv.take() {
            s.shutdown();
        }
    }

    pub(crate) fn remote_shutdown(&self) {
        self.remote_close(&mut self.remote.server.lock());
    }

    /// 設定の画面に出す状態。
    pub fn remote_status(&self) -> Result<Value> {
        let running = self.remote.server.lock().as_ref().map(|s| s.port);
        let (offer, waiting) = {
            let mut p = self.remote.pairing.lock();
            let now = Instant::now();
            (p.offer(now), p.waiting(now))
        };
        let devices = self.db.with(|c| {
            super::query_json(
                c,
                "SELECT id, name, created_at, last_used_at, json_extract(push_json, '$.to') IS NOT NULL AS push FROM remote_devices WHERE revoked_at IS NULL ORDER BY created_at DESC",
                [],
            )
        })?;
        let host = self.remote_public_host();
        let offer = offer.map(|(code, left)| {
            let url = host.as_ref().map(|h| rules::pair_url(h, &code));
            let qr = url.as_ref().and_then(|u| rules::qr_path(u));
            json!({
                "code": rules::code_shown(&code),
                "expiresInSec": left,
                "qr": qr.map(|(size, path)| json!({ "size": size, "path": path })),
            })
        });
        Ok(json!({
            "enabled": self.setting_bool(ENABLED_KEY, false),
            "running": running.is_some(),
            "error": *self.remote.error.lock(),
            "localUrl": running.map(|p| format!("http://127.0.0.1:{p}/")),
            "publicUrl": host.map(|h| format!("https://{h}/")),
            "offer": offer,
            "request": waiting.map(|r| json!({ "id": r.id, "name": r.name, "check": r.check })),
            "devices": devices,
        }))
    }

    /// Tailscale を通してスマホから開けるか（DEC-20261224-phone-over-tailscale）。読むだけで、開くコマンドは人が実行する。
    pub fn remote_tailscale(&self) -> Result<Value> {
        let port = self.remote_port();
        let path_env = probe::launch_path(Path::new("/usr/bin/true"), &self.extra_path_dirs());
        let app = Path::new(tailscale::APP_EXE);
        let exe = tailscale::find(&path_env, app);
        let (state, host, error) = match &exe {
            None => ("missing", None, None),
            Some(exe) => match tailscale::read(exe, &path_env) {
                Err(e) => ("unknown", None, Some(e)),
                Ok((status, serve)) => match read_link(&status, &serve, port) {
                    None => ("unknown", None, None),
                    Some(l) => (l.state.as_str(), l.host, None),
                },
            },
        };
        let name = if exe.as_deref() == Some(app) {
            tailscale::APP_EXE
        } else {
            "tailscale"
        };
        Ok(json!({
            "state": state,
            "host": host,
            "error": error,
            "command": format!("{name} serve --bg {port}"),
        }))
    }

    // ---- 登録 ----

    fn remote_device_count(&self) -> Result<usize> {
        let n: i64 = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM remote_devices WHERE revoked_at IS NULL",
                [],
                |r| r.get(0),
            )?)
        })?;
        Ok(n as usize)
    }

    /// 合言葉を出す（Mac の画面の操作）。
    pub fn remote_pair_begin(&self) -> Result<Value> {
        if self.remote.server.lock().is_none() {
            return Err(AppError::conflict(tr!(
                "先に「スマホから使う」をオンにしてください",
                "Turn on “Use from your phone” first"
            )));
        }
        if self.remote_device_count()? >= MAX_DEVICES {
            return Err(AppError::conflict(trf!(
                "登録できる端末は{MAX_DEVICES}台までです。使っていない端末を解除してください",
                "Up to {MAX_DEVICES} devices can be registered. Remove one you don't use"
            )));
        }
        let code = loop {
            // UUID の決まった桁を避けるため、ハッシュを通した一様な値から作る
            let raw = hex::decode(sha256_hex(random_token().as_bytes())).unwrap_or_default();
            let code = rules::code_from_bytes(&raw);
            if rules::code_is_complete(&code) {
                break code;
            }
        };
        self.remote.pairing.lock().begin(code, Instant::now());
        self.emit("remote", None);
        self.remote_status()
    }

    pub fn remote_pair_cancel(&self) -> Result<Value> {
        self.remote.pairing.lock().cancel();
        self.emit("remote", None);
        self.remote_status()
    }

    /// 端末の登録を許可する・断る（Mac の画面の操作）。
    pub fn remote_pair_answer(&self, id: &str, allow: bool) -> Result<Value> {
        let ok = self.remote.pairing.lock().answer(id, allow, Instant::now());
        self.emit("remote", None);
        if !ok {
            return Err(AppError::conflict(tr!(
                "この登録は期限が切れました。もう一度、合言葉を出してください",
                "This registration has expired. Show a new code"
            )));
        }
        self.remote_status()
    }

    fn remote_pair_submit(&self, code: &str, name: &str) -> Result<Value> {
        let name = rules::clean_name(name);
        let name = if name.is_empty() {
            tr!("スマホ", "Phone").to_string()
        } else {
            name
        };
        let seed = u32::from_str_radix(&sha256_hex(random_token().as_bytes())[..8], 16);
        let check = format!("{:04}", seed.unwrap_or(0) % 10_000);
        let claim = random_token();
        let req = PairRequest {
            id: new_id("pair"),
            name,
            check: check.clone(),
        };
        let ok = self.remote.pairing.lock().submit(
            &rules::normalize_code(code),
            req,
            claim.clone(),
            Instant::now(),
        );
        self.emit("remote", None);
        if !ok {
            return Err(AppError::denied(tr!(
                "合言葉が違うか、期限が切れています。Mac の画面で出し直してください",
                "The code is wrong or has expired. Show a new one on the Mac"
            )));
        }
        Ok(json!({ "claim": claim, "check": check }))
    }

    fn remote_pair_claim(&self, claim: &str) -> Result<Claim> {
        let state = self.remote.pairing.lock().claim(claim, Instant::now());
        match state {
            ClaimState::Waiting => Ok(Claim::Waiting),
            ClaimState::Gone => Err(AppError::denied(tr!(
                "登録されませんでした。Mac の画面で、もう一度合言葉を出してください",
                "The device was not registered. Show a new code on the Mac"
            ))),
            ClaimState::Approved(name) => {
                let key = DeviceKey {
                    cookie: random_token(),
                    page: random_token(),
                };
                self.db.with(|c| {
                    c.execute(
                        "INSERT INTO remote_devices(id, name, token_hash, created_at) VALUES(?1,?2,?3,?4)",
                        params![new_id("dev"), name, key_hash(&key), now_str()],
                    )?;
                    Ok(())
                })?;
                self.emit("remote", None);
                Ok(Claim::Ready(key))
            }
        }
    }

    /// 端末の登録を解除する（Mac の画面の操作）。次の要求から使えない。
    pub fn remote_device_revoke(&self, id: &str) -> Result<Value> {
        let n = self.db.with(|c| {
            Ok(c.execute(
                "UPDATE remote_devices SET revoked_at=?2, push_json=NULL WHERE id=?1 AND revoked_at IS NULL",
                params![id, now_str()],
            )?)
        })?;
        if n == 0 {
            return Err(AppError::not_found(tr!(
                "端末が見つかりません",
                "Device not found"
            )));
        }
        // 変更を待っている要求もここで目を覚まし、解除に気づく
        self.emit("remote", None);
        self.remote_status()
    }

    fn remote_authorize(&self, key: &DeviceKey) -> Option<Device> {
        let hash = key_hash(key);
        let d = self
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT id, name FROM remote_devices WHERE token_hash=?1 AND revoked_at IS NULL",
                    [&hash],
                    |r| {
                        Ok(Device {
                            id: r.get(0)?,
                            name: r.get(1)?,
                        })
                    },
                )
                .ok())
            })
            .ok()
            .flatten()?;
        let due = {
            let mut used = self.remote.used.lock();
            let due = used.get(&d.id).is_none_or(|t| t.elapsed() >= USED_EVERY);
            if due {
                used.insert(d.id.clone(), Instant::now());
            }
            due
        };
        if due {
            let r = self.db.with(|c| {
                c.execute(
                    "UPDATE remote_devices SET last_used_at=?2 WHERE id=?1",
                    params![d.id, now_str()],
                )?;
                Ok(())
            });
            if let Err(e) = r {
                log::warn!("remote device last use: {e:?}");
            }
        }
        Some(d)
    }

    // ---- 操作 ----

    /// 登録した端末からの1件の操作。
    pub(crate) fn remote_call(
        &self,
        device: &Device,
        method: &str,
        params: &Value,
    ) -> Result<Value> {
        let m = METHODS.iter().find(|m| m.name == method).ok_or_else(|| {
            AppError::denied(tr!(
                "スマホからは使えない操作です",
                "This action isn't available from the phone"
            ))
        })?;
        let r = match m.call {
            Call::Any(f) => f(self, params),
            Call::Own(f) => f(self, device, params),
        };
        if m.act {
            // 新しい作業は、できたもの（セッションかタスク）を残す
            let made = r.as_ref().ok().and_then(audit_target);
            let mut target = audit_target(params).or(made);
            // 何と答えたかは残す（許可か拒否か。理由・答えの文は残さない）
            if let (Some(t), Some(d)) = (target.as_mut(), params["answer"]["decision"].as_str()) {
                t.push_str(&format!(" decision={}", truncate(d, 20)));
            }
            self.audit_insert(
                ("device", None, Some(&device.id)),
                m.name,
                "act",
                target,
                &r,
            );
        }
        r
    }

    #[cfg(test)]
    pub(crate) fn emit_cursor_for_test(&self) -> u64 {
        self.remote.changes.log.lock().last
    }

    // ---- バックアップの復元 ----

    /// 復元しても、解除した端末が使えるようにならず、切ったスマホの口が開かないようにする（今の登録と設定を引き継ぐ）
    pub(crate) fn remote_keep(&self) -> Result<RemoteKeep> {
        let devices = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, name, token_hash, created_at, last_used_at, revoked_at, push_json FROM remote_devices",
            )?;
            let rows = st.query_map([], |r| {
                Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?])
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        })?;
        let defaults = default_settings();
        let settings = [ENABLED_KEY, PORT_KEY, PUBLIC_HOST_KEY]
            .into_iter()
            .map(|k| (k, self.setting(k).unwrap_or_else(|| defaults[k].clone())))
            .collect();
        Ok(RemoteKeep { devices, settings })
    }

    pub(crate) fn remote_carry_over(&self, keep: RemoteKeep) -> Result<()> {
        self.db.tx(|tx| {
            tx.execute("DELETE FROM remote_devices", [])?;
            for d in &keep.devices {
                tx.execute(
                    "INSERT INTO remote_devices(id, name, token_hash, created_at, last_used_at, revoked_at, push_json) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    rusqlite::params_from_iter(d.iter()),
                )?;
            }
            for (k, v) in &keep.settings {
                tx.execute(
                    "INSERT INTO settings(key, value_json) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json",
                    params![k, v.to_string()],
                )?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_numbered_and_gaps_ask_for_a_reload() {
        let c = Changes::default();
        c.set_closed(false);
        let e = c.epoch.clone();
        let zero = Duration::ZERO;
        assert_eq!(c.wait(&e, 0, zero)["changes"], json!([]));
        c.push("runs", Some("r1"));
        c.push("runs", Some("r1"));
        c.push("attention", None);
        let v = c.wait(&e, 0, zero);
        assert_eq!(
            (v["cursor"].as_u64(), v["reset"].as_bool()),
            (Some(3), Some(false))
        );
        assert_eq!(
            v["changes"].as_array().unwrap().len(),
            2,
            "同じものはまとめる"
        );
        assert_eq!(c.wait(&e, 2, zero)["changes"][0]["entity"], "attention");
        // 別の起動の番号・先の番号・古すぎる番号
        assert_eq!(c.wait("other", 1, zero)["reset"], true);
        assert_eq!(c.wait(&e, 9, zero)["reset"], true);
        for _ in 0..CHANGE_KEEP {
            c.push("runs", None);
        }
        assert_eq!(c.wait(&e, 1, zero)["reset"], true);
    }

    #[test]
    fn waiting_ends_on_a_change_and_on_close() {
        let c = Arc::new(Changes::default());
        c.set_closed(false);
        let e = c.epoch.clone();
        for close in [false, true] {
            let since = c.log.lock().last;
            let (c2, e2) = (c.clone(), e.clone());
            let t = std::thread::spawn(move || c2.wait(&e2, since, Duration::from_secs(20)));
            std::thread::sleep(Duration::from_millis(50));
            let at = Instant::now();
            if close {
                c.set_closed(true);
            } else {
                c.push("runs", None);
            }
            let v = t.join().unwrap();
            assert!(at.elapsed() < Duration::from_secs(5));
            assert_eq!(v["changes"].as_array().unwrap().is_empty(), close);
        }
    }

    /// 端末に許す操作を増やすときは、ここも直す（うっかり広げない）
    #[test]
    fn allowed_methods_are_exactly_these() {
        let names = |act: bool| -> Vec<&str> {
            METHODS
                .iter()
                .filter(|m| m.act == act)
                .map(|m| m.name)
                .collect()
        };
        assert_eq!(
            names(false),
            [
                "app_info",
                "session_list",
                "attention_list",
                "session_now",
                "conversation_read",
                "approval_pending",
                "project_list",
                "project_repo_branches",
                "profile_list",
                "work_preview",
                "push_state",
            ]
        );
        assert_eq!(
            names(true),
            [
                "work_start",
                "session_send_prompt",
                "session_stop",
                "approval_answer",
                "push_on",
                "push_off",
            ]
        );
    }
}
