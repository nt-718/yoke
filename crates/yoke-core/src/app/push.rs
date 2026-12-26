//! スマホへの通知（DEC-20261226-phone-alerts）：端末ごとのオン・オフと、答えを待っている会話の知らせ。
//!
//! - 既定はオフ。端末の画面で人がオンにしたものだけに送る。操作は自分の端末のことだけ
//! - 送るのは、種類（承認待ち・質問など）とタスク名だけ。コマンド・質問の文・会話は入れない
//! - 中身は端末の鍵で暗号化する（domain/push.rs）。送り先はブラウザの通知のサーバーだけ

use super::remote::{ENABLED_KEY, attention_list};
use super::{Core, Mode};
use crate::adapters::push::{self as net, PushReply, PushRequest};
use crate::adapters::remote::Device;
use crate::domain::push as rules;
use crate::error::{AppError, Result};
use crate::util::sha256_hex;
use p256::SecretKey;
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use parking_lot::Mutex;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use yoke_i18n::{tr, trf};

/// Mac の前ですぐ答えたものは、スマホを鳴らさない
const WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 20 });
const RETRY: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 5 });
/// スマホの電源が切れている間、サーバーが預かる時間
const TTL_SEC: u32 = 60 * 60;

type Sender = Arc<dyn Fn(&PushRequest) -> PushReply + Send + Sync>;

pub(crate) struct PushState {
    /// 知らせる前の間を置いている会話（同じ会話を重ねない）
    waiting: Mutex<HashSet<String>>,
    pub(crate) sender: Mutex<Sender>,
}

impl Default for PushState {
    fn default() -> Self {
        Self {
            waiting: Mutex::default(),
            sender: Mutex::new(Arc::new(net::post)),
        }
    }
}

/// remote_devices.push_json の中身
#[derive(Serialize, Deserialize)]
struct Stored {
    /// この端末に送るときの署名の鍵
    key: String,
    /// ブラウザが作った送り先。オンにするまでは None
    to: Option<Target>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Target {
    endpoint: String,
    p256dh: String,
    auth: String,
}

fn stored(c: &rusqlite::Connection, device: &str) -> Result<Option<Stored>> {
    let text: Option<String> = c
        .query_row(
            "SELECT push_json FROM remote_devices WHERE id=?1 AND revoked_at IS NULL",
            [device],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

fn store(c: &rusqlite::Connection, device: &str, v: Option<&Stored>) -> Result<()> {
    let text = v.map(serde_json::to_string).transpose()?;
    c.execute(
        "UPDATE remote_devices SET push_json=?2 WHERE id=?1 AND revoked_at IS NULL",
        params![device, text],
    )?;
    Ok(())
}

/// 端末の今の状態。オンにするときに使う鍵は、ここで初めて作る
pub(super) fn push_state(c: &Core, d: &Device, _: &Value) -> Result<Value> {
    let s = c.db.tx(|tx| {
        if let Some(s) = stored(tx, &d.id)? {
            return Ok(s);
        }
        let s = Stored {
            key: rules::b64(&SecretKey::random(&mut OsRng).to_bytes()),
            to: None,
        };
        store(tx, &d.id, Some(&s))?;
        Ok(s)
    })?;
    let key = rules::secret(&s.key).ok_or_else(|| AppError::internal("push key"))?;
    Ok(json!({
        "publicKey": rules::public_text(&key),
        "endpoint": s.to.map(|t| t.endpoint),
    }))
}

/// 通知を受け取る。初めてなら確かめの通知を1つ送り、送れなければオンにしない
pub(super) fn push_on(c: &Core, d: &Device, p: &Value) -> Result<Value> {
    let text = |k: &str| p[k].as_str().unwrap_or("").to_string();
    let to = Target {
        endpoint: text("endpoint"),
        p256dh: text("p256dh"),
        auth: text("auth"),
    };
    if rules::endpoint_origin(&to.endpoint).is_none()
        || rules::Reader::new(&to.p256dh, &to.auth).is_none()
    {
        return Err(AppError::validation(tr!(
            "このブラウザの通知の送り先には対応していません",
            "This browser's notification service isn't supported"
        )));
    }
    let mut s = c.db.with(|x| stored(x, &d.id))?.ok_or_else(|| {
        AppError::conflict(tr!(
            "もう一度「通知を受け取る」を押してください",
            "Press “Get notifications” again"
        ))
    })?;
    let first = s.to.is_none();
    s.to = Some(to);
    if first {
        let sent = c.push_send(
            &s,
            "yoke",
            tr!("通知を受け取れるようになりました", "Notifications are on"),
            None,
        );
        match sent {
            Ok((200..=299, _)) => {}
            Ok((code, why)) => {
                log::warn!("push refused: {code} {why}");
                return Err(AppError::internal(trf!(
                    "通知のサーバーに断られました（{code}）。少し待って、もう一度試してください",
                    "The notification server refused it ({code}). Wait a moment and try again"
                )));
            }
            Err(e) => {
                log::warn!("push failed: {e}");
                return Err(AppError::internal(tr!(
                    "Mac から通知のサーバーにつながりません。Mac のネットワークを確かめてください",
                    "Your Mac can't reach the notification server. Check its network"
                )));
            }
        }
    }
    c.db.with(|x| store(x, &d.id, Some(&s)))?;
    c.emit("remote", None);
    Ok(json!({}))
}

pub(super) fn push_off(c: &Core, d: &Device, _: &Value) -> Result<Value> {
    c.db.with(|x| store(x, &d.id, None))?;
    c.emit("remote", None);
    Ok(json!({}))
}

impl Core {
    /// 通知を受け取る端末
    fn push_devices(&self) -> Result<Vec<(String, Stored)>> {
        let rows: Vec<(String, String)> = self.db.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT id, push_json FROM remote_devices WHERE revoked_at IS NULL AND push_json IS NOT NULL",
            )?;
            let v = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(v)
        })?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, t)| Some((id, serde_json::from_str::<Stored>(&t).ok()?)))
            .filter(|(_, s)| s.to.is_some())
            .collect())
    }

    fn push_send(&self, s: &Stored, title: &str, body: &str, run_id: Option<&str>) -> PushReply {
        let bad = || "bad subscription".to_string();
        let to = s.to.as_ref().ok_or_else(bad)?;
        let origin = rules::endpoint_origin(&to.endpoint).ok_or_else(bad)?;
        let reader = rules::Reader::new(&to.p256dh, &to.auth).ok_or_else(bad)?;
        let key = rules::secret(&s.key).ok_or_else(bad)?;
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        let text = json!({ "title": title, "body": body, "run": run_id }).to_string();
        let r = PushRequest {
            url: to.endpoint.clone(),
            authorization: rules::signature(&key, origin, chrono::Utc::now().timestamp()),
            topic: sha256_hex(run_id.unwrap_or("yoke").as_bytes())[..32].to_string(),
            ttl_sec: TTL_SEC,
            body: rules::seal(
                text.as_bytes(),
                &reader,
                &SecretKey::random(&mut OsRng),
                &salt,
            )
            .ok_or_else(bad)?,
        };
        let send = self.remote.push.sender.lock().clone();
        send(&r)
    }

    /// 答えを待ち始めた会話を、少し待ってもそのままなら知らせる
    pub(crate) fn push_when_waiting(&self, run_id: &str) {
        let ready = self.mode == Mode::Real
            && self.setting_bool(ENABLED_KEY, false)
            && self.push_devices().is_ok_and(|d| !d.is_empty());
        let Some(core) = self.try_arc().filter(|_| ready) else {
            return;
        };
        if !self.remote.push.waiting.lock().insert(run_id.to_string()) {
            return;
        }
        let (weak, run) = (Arc::downgrade(&core), run_id.to_string());
        let spawned = std::thread::Builder::new()
            .name("yoke-push".into())
            .spawn(move || {
                std::thread::sleep(WAIT);
                let Some(core) = weak.upgrade() else { return };
                core.remote.push.waiting.lock().remove(&run);
                if let Err(e) = core.push_waiting(&run) {
                    log::warn!("push: {e:?}");
                }
            });
        if spawned.is_err() {
            self.remote.push.waiting.lock().remove(run_id);
        }
    }

    fn push_waiting(&self, run_id: &str) -> Result<()> {
        let rows = attention_list(self, &Value::Null)?;
        let Some(a) = rows.as_array().into_iter().flatten().find(|a| {
            a["runId"] == run_id && matches!(a["kind"].as_str(), Some("approval" | "input"))
        }) else {
            return Ok(());
        };
        let ctx = self.run_ctx(run_id)?;
        // スマホの一覧に出ないもの（アシスタント）は知らせない
        let listed: bool = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT kind='normal' FROM projects WHERE id=?1",
                [&ctx.project_id],
                |r| r.get(0),
            )?)
        })?;
        if !listed || !self.setting_bool(ENABLED_KEY, false) {
            return Ok(());
        }
        let title = match (a["asks"].as_str(), a["kind"].as_str()) {
            (Some("question"), _) => tr!("質問", "Question"),
            (Some("plan"), _) => tr!("計画の確認", "Plan review"),
            (_, Some("input")) => tr!("入力待ち", "Needs input"),
            _ => tr!("承認待ち", "Needs approval"),
        };
        let task = ctx.task_title;
        for (device, s) in self.push_devices()? {
            let mut r = self.push_send(&s, title, &task, Some(run_id));
            if matches!(r, Err(_) | Ok((429 | 500..=599, _))) {
                std::thread::sleep(RETRY);
                r = self.push_send(&s, title, &task, Some(run_id));
            }
            match r {
                Ok((200..=299, _)) => {}
                // ブラウザの側でなくなった送り先。画面を開いたときに、もう一度オンにできる
                Ok((404 | 410, _)) => {
                    self.db.with(|c| {
                        let same = stored(c, &device)?.is_some_and(|now| now.to == s.to);
                        if same {
                            store(c, &device, None)
                        } else {
                            Ok(())
                        }
                    })?;
                    self.emit("remote", None);
                }
                Ok((code, why)) => log::warn!("push refused: {code} {why}"),
                Err(e) => log::warn!("push failed: {e}"),
            }
        }
        Ok(())
    }
}
