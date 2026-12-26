//! Tailscale の状態の読み取り（DEC-20261224-phone-over-tailscale）。`tailscale status --json` と `tailscale serve status --json` から、
//! スマホの画面を開けるかと、開く名前だけを取り出す（利用者名・ほかの端末は使わない）。

use super::remote::normalize_public_host;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// ログインしていない・切れている
    Stopped,
    /// つながっているが、yoke のポートはまだ開いていない
    Unset,
    /// 名前の入口を、ほかのものが使っている
    Taken,
    /// 自分の端末から https で開ける
    Ready,
    /// Funnel でインターネットに公開している
    Public,
}

impl LinkState {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkState::Stopped => "stopped",
            LinkState::Unset => "unset",
            LinkState::Taken => "taken",
            LinkState::Ready => "ready",
            LinkState::Public => "public",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub state: LinkState,
    /// この Mac の名前（mac.example.ts.net）
    pub host: Option<String>,
}

/// status と serve は、それぞれの `--json` の出力。形が違えば None
pub fn read_link(status: &Value, serve: &Value, port: u16) -> Option<Link> {
    let running = status.get("BackendState")?.as_str()? == "Running";
    let host = status["Self"]["DNSName"]
        .as_str()
        .and_then(|n| normalize_public_host(n.trim_end_matches('.')));
    let state = match (&host, running) {
        (_, false) => LinkState::Stopped,
        (None, true) => LinkState::Unset,
        (Some(h), true) => serve_state(serve, h, port),
    };
    Some(Link { state, host })
}

fn serve_state(serve: &Value, host: &str, port: u16) -> LinkState {
    // 前面で動かしている分（--bg なし）は Foreground の中に、同じ形で入る
    let configs: Vec<&Value> = std::iter::once(serve)
        .chain(
            serve["Foreground"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values()),
        )
        .collect();
    let entry = format!("{host}:443");
    let funnel = |at: &str| configs.iter().any(|c| c["AllowFunnel"][at] == true);
    let mut state = LinkState::Unset;
    for c in &configs {
        if c["TCP"]["443"]["TCPForward"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
        {
            state = LinkState::Taken;
        }
        for (at, web) in c["Web"].as_object().into_iter().flatten() {
            for (path, handler) in web["Handlers"].as_object().into_iter().flatten() {
                let ours = handler["Proxy"]
                    .as_str()
                    .is_some_and(|p| is_local_port(p, port));
                if ours && funnel(at) {
                    return LinkState::Public;
                }
                if *at == entry && path == "/" {
                    state = if ours {
                        LinkState::Ready
                    } else {
                        LinkState::Taken
                    };
                }
            }
        }
    }
    state
}

/// 転送先（`3000`・`localhost:3000`・`http://127.0.0.1:3000/`）が、この Mac のそのポートか
fn is_local_port(target: &str, port: u16) -> bool {
    let t = target.strip_prefix("http://").unwrap_or(target);
    let t = t.strip_suffix('/').unwrap_or(t);
    let (host, p) = t.rsplit_once(':').unwrap_or(("127.0.0.1", t));
    ["127.0.0.1", "localhost"].contains(&host) && p.parse() == Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status(state: &str) -> Value {
        json!({ "BackendState": state, "Self": { "DNSName": "mac.example.ts.net." }, "User": {} })
    }
    fn web(at: &str, path: &str, proxy: &str) -> Value {
        json!({ "TCP": { "443": { "HTTPS": true } }, "Web": { at: { "Handlers": { path: { "Proxy": proxy } } } } })
    }
    fn state(serve: Value) -> LinkState {
        read_link(&status("Running"), &serve, 47615).unwrap().state
    }

    #[test]
    fn link_is_ready_only_when_the_name_points_to_yoke() {
        let at = "mac.example.ts.net:443";
        assert_eq!(state(json!({})), LinkState::Unset);
        assert_eq!(state(Value::Null), LinkState::Unset);
        for p in ["http://127.0.0.1:47615", "http://localhost:47615/", "47615"] {
            assert_eq!(state(web(at, "/", p)), LinkState::Ready, "{p}");
        }
        for p in ["http://127.0.0.1:3000", "http://10.0.0.2:47615", "476150"] {
            assert_eq!(state(web(at, "/", p)), LinkState::Taken, "{p}");
        }
        // 別の名前のポート・別のパスは、名前の入口を使っていない
        let yoke = "http://127.0.0.1:47615";
        assert_eq!(
            state(web("mac.example.ts.net:8443", "/", yoke)),
            LinkState::Unset
        );
        assert_eq!(state(web(at, "/x", yoke)), LinkState::Unset);
        assert_eq!(
            state(json!({ "TCP": { "443": { "TCPForward": "127.0.0.1:22" } } })),
            LinkState::Taken
        );
        // 前面で動かしている分
        assert_eq!(
            state(json!({ "Foreground": { "s1": web(at, "/", yoke) } })),
            LinkState::Ready
        );
    }

    #[test]
    fn public_exposure_is_reported() {
        for at in ["mac.example.ts.net:443", "mac.example.ts.net:8443"] {
            let mut v = web(at, "/", "http://127.0.0.1:47615");
            v["AllowFunnel"] = json!({ at: true });
            assert_eq!(state(v.clone()), LinkState::Public, "{at}");
            assert_eq!(
                state(json!({ "Foreground": { "s1": v } })),
                LinkState::Public
            );
        }
        let mut other = web("mac.example.ts.net:443", "/", "3000");
        other["AllowFunnel"] = json!({ "mac.example.ts.net:443": true });
        assert_eq!(state(other), LinkState::Taken, "公開しているのは別のもの");
    }

    #[test]
    fn stopped_and_unknown_shapes() {
        for s in ["Stopped", "NeedsLogin", "Starting"] {
            let l = read_link(&status(s), &json!({}), 47615).unwrap();
            assert_eq!(l.state, LinkState::Stopped);
            assert_eq!(l.host.as_deref(), Some("mac.example.ts.net"));
        }
        let no_name = json!({ "BackendState": "Running", "Self": { "DNSName": "" } });
        let l = read_link(&no_name, &json!({}), 47615).unwrap();
        assert_eq!((l.state, l.host), (LinkState::Unset, None));
        assert_eq!(read_link(&json!({ "x": 1 }), &json!({}), 47615), None);
    }
}
