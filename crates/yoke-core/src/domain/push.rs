//! スマホへの通知（Web Push。DEC-20261226-phone-alerts）の決まり：送り先の検査・中身の暗号化（RFC 8291）・送り手の署名（RFC 8292）。
//! 乱数と時刻は呼び出し側が渡す。中身は端末のブラウザだけが読める（途中の Apple・Google などのサーバーには読めない）。

use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde_json::json;
use sha2::Sha256;

/// 1つにまとめて送る大きさ（RFC 8188 の rs）。通知の中身はこれよりずっと短い
const RECORD: u32 = 4096;
const TEXT_MAX: usize = 3000;
/// 署名の期限（サーバーの上限は24時間）
const TOKEN_SEC: i64 = 12 * 60 * 60;
/// 送り手の連絡先。Apple は空を断る。個人の連絡先は入れない
const CONTACT: &str = "mailto:noreply@example.com";

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

/// 送り先の URL の `https://ホスト`。ブラウザの通知のサーバーでなければ None。
/// 端末が送り先を決めるので、Mac からほかの場所へ送らせない。URL は curl の設定にも書くため、使える文字も絞る
pub fn endpoint_origin(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let plain = url.len() <= 2048
        && url
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?=&%+,".contains(&b))
        && host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'));
    let known = matches!(
        host,
        "fcm.googleapis.com" | "updates.push.services.mozilla.com"
    ) || host.ends_with(".push.apple.com")
        || host.ends_with(".notify.windows.com")
        || (host.ends_with(".google.com") && path.starts_with("fcm/"));
    (plain && known && !path.is_empty()).then(|| &url[.."https://".len() + host.len()])
}

/// 端末のブラウザが作った、中身を読むための鍵
pub struct Reader {
    key: PublicKey,
    auth: Vec<u8>,
}

impl Reader {
    pub fn new(p256dh: &str, auth: &str) -> Option<Self> {
        let key = PublicKey::from_sec1_bytes(&unb64(p256dh)?).ok()?;
        let auth = unb64(auth)?;
        (auth.len() == 16).then_some(Self { key, auth })
    }
}

fn point(k: &PublicKey) -> Vec<u8> {
    k.to_encoded_point(false).as_bytes().to_vec()
}

/// 鍵の文字列（保存用）から、署名の鍵を作る
pub fn secret(key: &str) -> Option<SecretKey> {
    SecretKey::from_slice(&unb64(key)?).ok()
}

pub fn public_text(key: &SecretKey) -> String {
    b64(&point(&key.public_key()))
}

/// 両方の公開鍵と auth・salt から、暗号の鍵と nonce を作る（RFC 8291 3.4）
fn keys(
    shared: &p256::ecdh::SharedSecret,
    auth: &[u8],
    [reader, once]: [&[u8]; 2],
    salt: &[u8],
) -> Option<([u8; 16], [u8; 12])> {
    let mut ikm = [0u8; 32];
    let info = [b"WebPush: info\0".as_slice(), reader, once].concat();
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
        .expand(&info, &mut ikm)
        .ok()?;
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let (mut key, mut nonce) = ([0u8; 16], [0u8; 12]);
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut key).ok()?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).ok()?;
    Some((key, nonce))
}

/// 中身を暗号化する。`once` と `salt` は1回ごとに新しく作る
pub fn seal(text: &[u8], to: &Reader, once: &SecretKey, salt: &[u8; 16]) -> Option<Vec<u8>> {
    if text.len() > TEXT_MAX {
        return None;
    }
    let (theirs, ours) = (point(&to.key), point(&once.public_key()));
    let shared = p256::ecdh::diffie_hellman(once.to_nonzero_scalar(), to.key.as_affine());
    let (key, nonce) = keys(&shared, &to.auth, [&theirs, &ours], salt)?;
    // 0x02 は最後のまとまりの印
    let sealed = Aes128Gcm::new_from_slice(&key)
        .ok()?
        .encrypt(Nonce::from_slice(&nonce), [text, &[2]].concat().as_slice())
        .ok()?;
    let mut out = salt.to_vec();
    out.extend(RECORD.to_be_bytes());
    out.push(ours.len() as u8);
    out.extend(ours);
    out.extend(sealed);
    Some(out)
}

/// 端末のブラウザの側（テスト用）
#[cfg(test)]
pub(crate) fn unseal(body: &[u8], me: &SecretKey, auth: &str) -> Option<Vec<u8>> {
    let (salt, once, sealed) = (body.get(..16)?, body.get(21..86)?, body.get(86..)?);
    let theirs = PublicKey::from_sec1_bytes(once).ok()?;
    let shared = p256::ecdh::diffie_hellman(me.to_nonzero_scalar(), theirs.as_affine());
    let (key, nonce) = keys(
        &shared,
        &unb64(auth)?,
        [&point(&me.public_key()), once],
        salt,
    )?;
    let mut text = Aes128Gcm::new_from_slice(&key)
        .ok()?
        .decrypt(Nonce::from_slice(&nonce), sealed)
        .ok()?;
    (text.pop() == Some(2)).then_some(text)
}

/// 送り手の証明（Authorization の値）。送り先のサーバーごと・12時間まで
pub fn signature(key: &SecretKey, origin: &str, now: i64) -> String {
    let part = |v: serde_json::Value| b64(v.to_string().as_bytes());
    let head = format!(
        "{}.{}",
        part(json!({ "typ": "JWT", "alg": "ES256" })),
        part(json!({ "aud": origin, "exp": now + TOKEN_SEC, "sub": CONTACT }))
    );
    let sig: Signature = SigningKey::from(key).sign(head.as_bytes());
    format!(
        "vapid t={head}.{}, k={}",
        b64(&sig.to_bytes()),
        public_text(key)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    /// RFC 8291 の付録 A の例と、1バイトも違わない
    #[test]
    fn sealing_matches_the_rfc_example() {
        let to = Reader::new(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "BTBZMqHH6r4Tts7J_aSIgg",
        )
        .unwrap();
        let once = secret("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap();
        let salt: [u8; 16] = unb64("DGv6ra1nlYgDCS1FRnbzlw").unwrap().try_into().unwrap();
        let out = seal(
            b"When I grow up, I want to be a watermelon",
            &to,
            &once,
            &salt,
        )
        .unwrap();
        assert_eq!(
            b64(&out),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
        assert!(seal(&[0; TEXT_MAX + 1], &to, &once, &salt).is_none());
    }

    #[test]
    fn the_signature_is_for_one_server_and_expires() {
        let key = secret("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap();
        let h = signature(&key, "https://web.push.apple.com", 1_000);
        let (t, k) = h
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(k, public_text(&key));
        let parts: Vec<&str> = t.split('.').collect();
        let claims: serde_json::Value = serde_json::from_slice(&unb64(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        assert_eq!(claims["exp"], 1_000 + TOKEN_SEC);
        let sig = Signature::from_slice(&unb64(parts[2]).unwrap()).unwrap();
        SigningKey::from(&key)
            .verifying_key()
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig)
            .unwrap();
    }

    #[test]
    fn only_browser_push_servers_are_accepted() {
        for (ok, origin) in [
            (
                "https://fcm.googleapis.com/fcm/send/a:B-c_1",
                "https://fcm.googleapis.com",
            ),
            (
                "https://jmt17.google.com/fcm/send/a:b",
                "https://jmt17.google.com",
            ),
            (
                "https://web.push.apple.com/QOk-1",
                "https://web.push.apple.com",
            ),
            (
                "https://updates.push.services.mozilla.com/wpush/v2/g",
                "https://updates.push.services.mozilla.com",
            ),
            (
                "https://wns2-by3p.notify.windows.com/w/?token=B%2b",
                "https://wns2-by3p.notify.windows.com",
            ),
        ] {
            assert_eq!(endpoint_origin(ok), Some(origin), "{ok}");
        }
        for bad in [
            "http://fcm.googleapis.com/a",
            "https://127.0.0.1/a",
            "https://localhost:47615/a",
            "https://fcm.googleapis.com",
            "https://fcm.googleapis.com/",
            "https://fcm.googleapis.com:8443/a",
            "https://user@fcm.googleapis.com/a",
            "https://fcm.googleapis.com.evil.example/a",
            "https://evilpush.apple.com/a",
            "https://docs.google.com/a",
            "https://FCM.googleapis.com/a",
            "https://web.push.apple.com/a\"\nurl = \"https://evil.example/",
            "https://web.push.apple.com/a b",
            "",
        ] {
            assert_eq!(endpoint_origin(bad), None, "{bad}");
        }
    }

    #[test]
    fn broken_browser_keys_are_refused() {
        let key = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
        assert!(Reader::new(key, "BTBZMqHH6r4Tts7J_aSIgg").is_some());
        assert!(Reader::new(key, "BTBZ").is_none());
        assert!(Reader::new("BCVx", "BTBZMqHH6r4Tts7J_aSIgg").is_none());
        assert!(Reader::new("", "").is_none());
    }
}
