//! スマホの画面（DEC-20261224-phone-remote）の純粋な判定：接続先の名前・送信元の検査、合言葉、画面のファイルの範囲。

use std::time::{Duration, Instant};

/// 既定の待ち受けポート（127.0.0.1 だけ）
pub const DEFAULT_PORT: u16 = 47615;
/// 合言葉・登録の確認の有効期間
pub const PAIR_TTL: Duration = Duration::from_secs(5 * 60);
/// 合言葉を間違えられる回数。超えたら合言葉を捨てる
pub const PAIR_MAX_TRIES: u32 = 5;
const CODE_LEN: usize = 8;
/// 読み間違えやすい文字（0・O・1・I・L・U）を除く
const CODE_ALPHABET: &[u8; 30] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";
const NAME_MAX: usize = 40;

pub fn valid_port(n: f64) -> bool {
    n.fract() == 0.0 && (1024.0..=65535.0).contains(&n)
}

/// 公開先の名前（例：mac.example.ts.net）。小文字のホスト名だけを返す。ポート・パス・ユーザー名は受けない。
pub fn normalize_public_host(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_lowercase();
    let host = s.strip_prefix("https://").unwrap_or(&s);
    let host = host.strip_suffix('/').unwrap_or(host);
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let last_is_name = host
        .rsplit('.')
        .next()
        .is_some_and(|l| l.bytes().any(|b| b.is_ascii_alphabetic()));
    (host.len() <= 253 && host.contains('.') && host.split('.').all(label) && last_is_name)
        .then(|| host.to_string())
}

/// `Host` が自分あてか。合えば、その名前で開いたページの送信元（Origin）を返す。
/// 別の名前を 127.0.0.1 に向けたページ（DNS rebinding）からの要求を断るため、決めた名前だけを受ける。
pub fn expected_origin(host: &str, port: u16, public_host: Option<&str>) -> Option<String> {
    let host = host.trim().to_ascii_lowercase();
    if host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}") {
        return Some(format!("http://{host}"));
    }
    public_host
        .filter(|p| host == **p || host.strip_suffix(":443") == Some(*p))
        .map(|p| format!("https://{p}"))
}

/// 合言葉（表示は4文字ずつ区切る）。bytes は乱数
pub fn code_from_bytes(bytes: &[u8]) -> String {
    let n = CODE_ALPHABET.len();
    // 偏りが出る端の値は使わない
    let limit = 256 - 256 % n;
    bytes
        .iter()
        .filter(|b| usize::from(**b) < limit)
        .take(CODE_LEN)
        .map(|b| char::from(CODE_ALPHABET[usize::from(*b) % n]))
        .collect()
}

pub fn code_is_complete(code: &str) -> bool {
    code.len() == CODE_LEN
}

pub fn code_shown(code: &str) -> String {
    let (a, b) = code.split_at(CODE_LEN / 2);
    format!("{a}-{b}")
}

/// 入力された合言葉（空白・区切り・小文字を許す）
pub fn normalize_code(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(CODE_LEN + 1)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// 端末の名前。制御文字と、文字の向きを変える記号を除く（Mac の確認画面で別の文に見せない）
pub fn clean_name(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
        })
        .take(NAME_MAX)
        .collect();
    t.trim().to_string()
}

/// 登録の画面を、合言葉を入れた状態で開く場所。合言葉は # の後ろに置く（要求の記録に残らない）
pub fn pair_url(public_host: &str, code: &str) -> String {
    format!("https://{public_host}/#/pair/{code}")
}

/// スマホで読み取る QR：1辺のマス数と、黒いマスの SVG のパス（1マス＝1）
pub fn qr_path(text: &str) -> Option<(i32, String)> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = qr.size();
    let mut d = String::new();
    for y in 0..n {
        let mut x = 0;
        while x < n {
            let from = x;
            while x < n && qr.get_module(x, y) {
                x += 1;
            }
            if x > from {
                let w = x - from;
                d.push_str(&format!("M{from} {y}h{w}v1h-{w}z"));
            }
            x += 1;
        }
    }
    Some((n, d))
}

/// 配ってよい画面のファイル（Mac の画面の入口や、その他のファイルは配らない）
pub fn asset_path(url_path: &str) -> Option<String> {
    if url_path == "/" {
        return Some("mobile.html".into());
    }
    // ホーム画面への追加と通知（DEC-20261226-phone-alerts）。通知を受ける部品は、画面全体を受け持つために / の直下に置く
    if matches!(
        url_path,
        "/phone-sw.js" | "/phone.webmanifest" | "/phone-icon-180.png" | "/phone-icon-512.png"
    ) {
        return Some(url_path[1..].into());
    }
    let name = url_path.strip_prefix("/assets/")?;
    let ok = !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    ok.then(|| format!("assets/{name}"))
}

/// 端末の登録。人が Mac で合言葉を出す → スマホで入れる → 人が Mac で許可する → スマホが鍵を受け取る。
/// 一度に1台ずつ。乱数と時刻は呼び出し側が渡す。
#[derive(Default)]
pub struct Pairing {
    offer: Option<Offer>,
    request: Option<Request>,
}

struct Offer {
    code: String,
    expires: Instant,
    tries: u32,
}

struct Request {
    id: String,
    claim: String,
    name: String,
    check: String,
    expires: Instant,
    approved: bool,
}

/// 登録を求めている端末（Mac の確認に出す）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairRequest {
    pub id: String,
    pub name: String,
    /// スマホの画面にも出す番号（自分の端末かを見比べる）
    pub check: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimState {
    Waiting,
    /// 許可された（端末の名前）。一度だけ返す
    Approved(String),
    /// 断られた・期限切れ・知らない
    Gone,
}

impl Pairing {
    fn expire(&mut self, now: Instant) {
        self.offer.take_if(|o| now >= o.expires);
        self.request.take_if(|r| now >= r.expires);
    }

    /// 新しい合言葉を出す。前の合言葉と確認は使えなくなる
    pub fn begin(&mut self, code: String, now: Instant) {
        self.request = None;
        self.offer = Some(Offer {
            code,
            expires: now + PAIR_TTL,
            tries: 0,
        });
    }

    pub fn cancel(&mut self) {
        self.offer = None;
        self.request = None;
    }

    /// 合言葉（正規化済み）が合えば、合言葉を使い切って確認待ちにする
    pub fn submit(&mut self, code: &str, req: PairRequest, claim: String, now: Instant) -> bool {
        self.expire(now);
        let Some(o) = self.offer.as_mut() else {
            return false;
        };
        if !crate::util::ct_eq(&o.code, code) {
            o.tries += 1;
            if o.tries >= PAIR_MAX_TRIES {
                self.offer = None;
            }
            return false;
        }
        self.offer = None;
        self.request = Some(Request {
            id: req.id,
            claim,
            name: req.name,
            check: req.check,
            expires: now + PAIR_TTL,
            approved: false,
        });
        true
    }

    /// Mac の画面での答え。確認が残っていなければ false
    pub fn answer(&mut self, id: &str, allow: bool, now: Instant) -> bool {
        self.expire(now);
        let Some(r) = self.request.as_mut().filter(|r| r.id == id && !r.approved) else {
            return false;
        };
        if allow {
            r.approved = true;
        } else {
            self.request = None;
        }
        true
    }

    pub fn claim(&mut self, claim: &str, now: Instant) -> ClaimState {
        self.expire(now);
        match &self.request {
            Some(r) if !claim.is_empty() && crate::util::ct_eq(&r.claim, claim) => {
                if !r.approved {
                    return ClaimState::Waiting;
                }
                let name = r.name.clone();
                self.request = None;
                ClaimState::Approved(name)
            }
            _ => ClaimState::Gone,
        }
    }

    /// 出している合言葉と残りの秒数
    pub fn offer(&mut self, now: Instant) -> Option<(String, u64)> {
        self.expire(now);
        self.offer
            .as_ref()
            .map(|o| (o.code.clone(), (o.expires - now).as_secs()))
    }

    /// 答えを待っている端末
    pub fn waiting(&mut self, now: Instant) -> Option<PairRequest> {
        self.expire(now);
        self.request
            .as_ref()
            .filter(|r| !r.approved)
            .map(|r| PairRequest {
                id: r.id.clone(),
                name: r.name.clone(),
                check: r.check.clone(),
            })
    }
}

/// 1秒あたりの上限
pub struct RateWindow {
    since: Instant,
    count: u32,
    max: u32,
}

impl RateWindow {
    pub fn new(max: u32) -> Self {
        Self {
            since: Instant::now(),
            count: 0,
            max,
        }
    }
    pub fn allow(&mut self, now: Instant) -> bool {
        if now.duration_since(self.since) >= Duration::from_secs(1) {
            self.since = now;
            self.count = 0;
        }
        self.count += 1;
        self.count <= self.max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_host_is_a_plain_dns_name() {
        let n = normalize_public_host;
        assert_eq!(
            n(" https://Mac.Example.ts.net/ ").as_deref(),
            Some("mac.example.ts.net")
        );
        for bad in [
            "",
            "mac",
            "http://mac.example.ts.net",
            "mac.example.ts.net:8443",
            "a@mac.example.ts.net",
            "mac.example.ts.net/x",
            "-a.example.net",
            "a..net",
            "192.168.1.2",
            "*.example.net",
            "マック.example.net",
        ] {
            assert_eq!(n(bad), None, "{bad}");
        }
    }

    #[test]
    fn qr_covers_the_code_and_draws_only_squares() {
        let url = pair_url("mac.example.ts.net", "ABCD2345");
        assert_eq!(url, "https://mac.example.ts.net/#/pair/ABCD2345");
        let (n, d) = qr_path(&url).unwrap();
        let qr = qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium).unwrap();
        assert_eq!(n, qr.size());
        // パスを塗ったマスが、元の QR と同じ
        let mut cells = std::collections::HashSet::new();
        for part in d.split_terminator('z') {
            let (at, rest) = part.trim_start_matches('M').split_once('h').unwrap();
            let (x, y) = at.split_once(' ').unwrap();
            let w: i32 = rest.split_once('v').unwrap().0.parse().unwrap();
            let (x, y): (i32, i32) = (x.parse().unwrap(), y.parse().unwrap());
            cells.extend((x..x + w).map(|x| (x, y)));
        }
        for y in 0..n {
            for x in 0..n {
                assert_eq!(cells.contains(&(x, y)), qr.get_module(x, y), "{x},{y}");
            }
        }
        assert_eq!(qr_path(&"x".repeat(4000)), None);
    }

    #[test]
    fn only_known_hosts_are_accepted() {
        let e = |h: &str, p| expected_origin(h, 5000, p);
        assert_eq!(
            e("127.0.0.1:5000", None).as_deref(),
            Some("http://127.0.0.1:5000")
        );
        assert_eq!(
            e("localhost:5000", None).as_deref(),
            Some("http://localhost:5000")
        );
        assert_eq!(e("127.0.0.1:5001", None), None);
        assert_eq!(e("127.0.0.1", None), None);
        assert_eq!(e("evil.example:5000", None), None);
        assert_eq!(e("mac.example.ts.net", None), None);
        let p = Some("mac.example.ts.net");
        for h in [
            "mac.example.ts.net",
            "MAC.example.ts.net",
            "mac.example.ts.net:443",
        ] {
            assert_eq!(e(h, p).as_deref(), Some("https://mac.example.ts.net"));
        }
        assert_eq!(e("xmac.example.ts.net", p), None);
        assert_eq!(e("mac.example.ts.net:5000", p), None);
    }

    #[test]
    fn code_is_unambiguous_and_forgiving_to_type() {
        let code = code_from_bytes(&(0..=255).collect::<Vec<u8>>());
        assert!(code_is_complete(&code));
        assert_eq!(normalize_code(&code_shown(&code).to_lowercase()), code);
        assert!(!code_is_complete(&code_from_bytes(&[255; 32])));
        assert!(!code_is_complete(&normalize_code("ABCD-EFGH-J")));
    }

    #[test]
    fn device_names_cannot_disguise_the_confirmation() {
        assert_eq!(
            clean_name("  iPhone\n\u{202E}(Mac)\u{200B} "),
            "iPhone(Mac)"
        );
        assert_eq!(clean_name("\u{0007}\n"), "");
        assert_eq!(clean_name(&"あ".repeat(100)).chars().count(), NAME_MAX);
    }

    #[test]
    fn only_the_phone_page_and_its_assets_are_served() {
        assert_eq!(asset_path("/").as_deref(), Some("mobile.html"));
        assert_eq!(
            asset_path("/assets/mobile-Ab_1.js").as_deref(),
            Some("assets/mobile-Ab_1.js")
        );
        for name in ["phone-sw.js", "phone.webmanifest", "phone-icon-180.png"] {
            assert_eq!(asset_path(&format!("/{name}")).as_deref(), Some(name));
        }
        for bad in [
            "/phone-other.js",
            "/index.html",
            "/mobile.html",
            "/assets/",
            "/assets/../index.html",
            "/assets/a/b.js",
            "/assets/%2e%2e/x",
            "/assets/.env",
            "//assets/a.js",
            "",
        ] {
            assert_eq!(asset_path(bad), None, "{bad}");
        }
    }

    fn phone(id: &str) -> PairRequest {
        PairRequest {
            id: id.into(),
            name: "iPhone".into(),
            check: "1234".into(),
        }
    }

    #[test]
    fn pairing_needs_the_code_and_the_person_at_the_mac() {
        let t = Instant::now();
        let mut p = Pairing::default();
        // 合言葉を出していなければ、何を入れても進まない
        assert!(!p.submit("AAAA2222", phone("r0"), "c0".into(), t));
        p.begin("AAAA2222".into(), t);
        assert!(!p.submit("BBBB2222", phone("r0"), "c0".into(), t));
        assert!(p.submit("AAAA2222", phone("r1"), "c1".into(), t));
        assert_eq!(p.offer(t), None, "合言葉は1回だけ");
        assert!(!p.submit("AAAA2222", phone("r2"), "c2".into(), t));
        // Mac で押すまでは鍵を渡さない
        assert_eq!(p.claim("c1", t), ClaimState::Waiting);
        assert_eq!(p.waiting(t), Some(phone("r1")));
        assert!(!p.answer("r9", true, t));
        assert!(p.answer("r1", true, t));
        assert_eq!(p.claim("cX", t), ClaimState::Gone);
        assert_eq!(p.claim("", t), ClaimState::Gone);
        assert_eq!(p.claim("c1", t), ClaimState::Approved("iPhone".into()));
        assert_eq!(p.claim("c1", t), ClaimState::Gone, "鍵は1回だけ");
    }

    #[test]
    fn pairing_ends_on_denial_expiry_and_too_many_tries() {
        let t = Instant::now();
        let late = t + PAIR_TTL;
        let mut p = Pairing::default();
        p.begin("AAAA2222".into(), t);
        assert!(p.submit("AAAA2222", phone("r1"), "c1".into(), t));
        assert!(p.answer("r1", false, t));
        assert_eq!(p.claim("c1", t), ClaimState::Gone);

        p.begin("AAAA2222".into(), t);
        assert!(!p.submit("AAAA2222", phone("r1"), "c1".into(), late));

        p.begin("AAAA2222".into(), t);
        for _ in 0..PAIR_MAX_TRIES {
            assert!(!p.submit("ZZZZ2222", phone("r1"), "c1".into(), t));
        }
        assert!(!p.submit("AAAA2222", phone("r1"), "c1".into(), t));

        // 許可しても、受け取りに来なければ期限で消える
        p.begin("AAAA2222".into(), t);
        assert!(p.submit("AAAA2222", phone("r1"), "c1".into(), t));
        assert!(p.answer("r1", true, t));
        assert_eq!(p.claim("c1", late), ClaimState::Gone);

        // 新しい合言葉を出すと、前の確認は消える
        p.begin("AAAA2222".into(), t);
        assert!(p.submit("AAAA2222", phone("r1"), "c1".into(), t));
        p.begin("BBBB2222".into(), t);
        assert!(!p.answer("r1", true, t));
    }

    #[test]
    fn rate_window_resets_every_second() {
        let mut w = RateWindow::new(2);
        let t = Instant::now();
        assert!(w.allow(t) && w.allow(t) && !w.allow(t));
        assert!(w.allow(t + Duration::from_millis(1100)));
    }

    #[test]
    fn port_range() {
        assert!(valid_port(47615.0));
        assert!(!valid_port(80.0) && !valid_port(70000.0) && !valid_port(5000.5));
    }
}
