//! ツール（AIが使うスクリプト・OpenAPI）。種類の判定、OpenAPIの要約、起動時に渡す文。純粋関数。DEC-20261202-tools-and-library
//! yoke はファイルを参照するだけで、スクリプトを実行せず、APIへ接続しない。

use super::profile::looks_like_secret;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use yaml_rust2::parser::{Event, Parser};
use yoke_i18n::{tr, trf};

pub const NAME_MAX: usize = 80;
pub const PURPOSE_MAX: usize = 500;
pub const USAGE_MAX: usize = 2000;
/// OpenAPIとして読む大きさの上限
pub const OPENAPI_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// 一覧に出すエンドポイントの上限（件数は全部数える）
pub const ENDPOINTS_MAX: usize = 500;
/// YAMLの入れ子の上限。これより深い所は読まない
const YAML_DEPTH_MAX: usize = 64;
const SERVERS_MAX: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Script,
    Openapi,
    Other,
}

impl ToolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Script => "script",
            Self::Openapi => "openapi",
            Self::Other => "other",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Script, Self::Openapi, Self::Other]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Script => tr!("スクリプト", "Script"),
            Self::Openapi => "OpenAPI",
            Self::Other => tr!("ファイル", "File"),
        }
    }
}

const SCRIPT_EXT: &[&str] = &[
    "sh", "bash", "zsh", "fish", "py", "rb", "pl", "js", "mjs", "cjs", "ts", "mts", "cts", "php",
    "lua", "swift", "ps1", "awk", "sql",
];

fn ext_of(file_name: &str) -> String {
    file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// OpenAPIの定義でありうる拡張子か
pub fn may_be_openapi(file_name: &str) -> bool {
    matches!(ext_of(file_name).as_str(), "yaml" | "yml" | "json")
}

/// 中身と名前から種類を決める。openapi は、読めた場合だけ（拡張子だけでは決めない）。
pub fn detect_kind(file_name: &str, bytes: &[u8], executable: bool) -> ToolKind {
    if may_be_openapi(file_name)
        && std::str::from_utf8(bytes).is_ok_and(|t| parse_openapi(t).is_ok())
    {
        return ToolKind::Openapi;
    }
    if executable || bytes.starts_with(b"#!") || SCRIPT_EXT.contains(&ext_of(file_name).as_str()) {
        ToolKind::Script
    } else {
        ToolKind::Other
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub method: String,
    pub path: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiSummary {
    /// OpenAPI（Swagger）の版
    pub spec: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub servers: Vec<String>,
    pub endpoint_count: usize,
    pub endpoints: Vec<Endpoint>,
}

const METHODS: &[&str] = &[
    "get", "post", "put", "patch", "delete", "head", "options", "trace", "query",
];

/// 1行にして、長ければ切る
fn line(v: Option<&Value>, max: usize) -> Option<String> {
    let s = match v? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then(|| crate::util::truncate(&s, max))
}

/// OpenAPI（3.x）・Swagger（2.0）の要約。参照（$ref）はたどらない。
pub fn parse_openapi(text: &str) -> Result<ApiSummary, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root: Value = if text.trim_start().starts_with('{') {
        serde_json::from_str(text)
            .map_err(|e| trf!("JSONの構文エラー: {e}", "JSON syntax error: {e}"))?
    } else {
        yaml_value(text)?
    };
    let spec = line(root.get("openapi").or_else(|| root.get("swagger")), 20)
        .filter(|s| s.starts_with(|c: char| c.is_ascii_digit()))
        .ok_or_else(|| {
            tr!(
                "OpenAPI の定義ではありません（openapi / swagger の版がありません）",
                "Not an OpenAPI definition (no openapi / swagger version)"
            )
            .to_string()
        })?;
    let info = root.get("info");
    let mut endpoints = vec![];
    let mut count = 0;
    for (path, item) in root
        .get("paths")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(item) = item.as_object() else {
            continue;
        };
        for m in METHODS {
            let Some(op) = item.get(*m).and_then(Value::as_object) else {
                continue;
            };
            count += 1;
            if endpoints.len() < ENDPOINTS_MAX {
                endpoints.push(Endpoint {
                    method: m.to_ascii_uppercase(),
                    path: crate::util::truncate(path, 300),
                    summary: line(op.get("summary"), 200)
                        .or_else(|| line(op.get("operationId"), 200)),
                });
            }
        }
    }
    Ok(ApiSummary {
        spec,
        title: line(info.and_then(|i| i.get("title")), 200),
        version: line(info.and_then(|i| i.get("version")), 50),
        servers: servers_of(&root),
        endpoint_count: count,
        endpoints,
    })
}

fn servers_of(root: &Value) -> Vec<String> {
    if let Some(a) = root.get("servers").and_then(Value::as_array) {
        return a
            .iter()
            .filter_map(|s| line(s.get("url"), 300))
            .take(SERVERS_MAX)
            .collect();
    }
    // Swagger 2.0
    let Some(host) = line(root.get("host"), 200) else {
        return vec![];
    };
    let base = line(root.get("basePath"), 100).unwrap_or_default();
    let scheme = root
        .get("schemes")
        .and_then(Value::as_array)
        .and_then(|a| line(a.first(), 10))
        .unwrap_or_else(|| "https".into());
    vec![format!("{scheme}://{host}{base}")]
}

/// YAMLの最初の文書をJSONの値へ。スカラーはすべて文字列、別名（*alias）は展開しない（null）。
/// イベントを1つずつ読むので、別名の多重参照や深い入れ子で、メモリ・スタックを使い切らない。
fn yaml_value(text: &str) -> Result<Value, String> {
    enum Frame {
        Seq(Vec<Value>),
        Map(Map<String, Value>, Option<String>),
    }
    fn put(stack: &mut [Frame], root: &mut Value, v: Value) {
        match stack.last_mut() {
            None => *root = v,
            Some(Frame::Seq(a)) => a.push(v),
            Some(Frame::Map(m, key)) => match key.take() {
                None => *key = Some(v.as_str().unwrap_or("").to_string()),
                Some(k) => {
                    m.insert(k, v);
                }
            },
        }
    }
    let mut parser = Parser::new_from_str(text);
    let mut stack: Vec<Frame> = vec![];
    let mut root = Value::Null;
    // 上限より深い入れ子の中（捨てる）
    let mut skip = 0usize;
    loop {
        let (ev, _) = parser
            .next_token()
            .map_err(|e| trf!("YAMLの構文エラー: {e}", "YAML syntax error: {e}"))?;
        match ev {
            Event::StreamEnd | Event::DocumentEnd => return Ok(root),
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                if skip > 0 || stack.len() >= YAML_DEPTH_MAX {
                    skip += 1;
                } else {
                    stack.push(if matches!(ev, Event::SequenceStart(..)) {
                        Frame::Seq(vec![])
                    } else {
                        Frame::Map(Map::new(), None)
                    });
                }
            }
            Event::SequenceEnd | Event::MappingEnd => {
                if skip > 0 {
                    skip -= 1;
                    if skip == 0 {
                        put(&mut stack, &mut root, Value::Null);
                    }
                    continue;
                }
                let v = match stack.pop() {
                    Some(Frame::Seq(a)) => Value::Array(a),
                    Some(Frame::Map(m, _)) => Value::Object(m),
                    None => continue,
                };
                put(&mut stack, &mut root, v);
            }
            Event::Scalar(s, ..) if skip == 0 => put(&mut stack, &mut root, Value::String(s)),
            Event::Alias(_) if skip == 0 => put(&mut stack, &mut root, Value::Null),
            _ => {}
        }
    }
}

/// 名前・用途・呼び方の検証。整えた値を返す。
pub fn validate(
    name: &str,
    purpose: &str,
    usage: &str,
) -> Result<(String, String, String), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Err(trf!(
            "名前は1〜{NAME_MAX}文字の1行で入力してください",
            "The name must be a single line of 1–{NAME_MAX} characters"
        ));
    }
    let purpose = clean_text(purpose);
    if purpose.chars().count() > PURPOSE_MAX {
        return Err(trf!(
            "用途は{PURPOSE_MAX}文字までにしてください",
            "Keep the purpose within {PURPOSE_MAX} characters"
        ));
    }
    let usage = clean_text(usage);
    if usage.chars().count() > USAGE_MAX {
        return Err(trf!(
            "呼び方は{USAGE_MAX}文字までにしてください",
            "Keep the usage within {USAGE_MAX} characters"
        ));
    }
    if has_secret(&purpose) || has_secret(&usage) {
        return Err(tr!(
            "APIキーなどの秘密の値が含まれています。環境変数の名前（$API_KEY など）で書いてください",
            "It contains a secret such as an API key. Write the environment variable name instead (such as $API_KEY)"
        )
        .into());
    }
    Ok((name.to_string(), purpose, usage))
}

/// 改行とタブ以外の制御文字を除く
pub(crate) fn clean_text(s: &str) -> String {
    s.replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// 秘密の値そのものらしい語があるか（`--token=$TOKEN` のような名前の参照は通す）
pub(crate) fn has_secret(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "=\"'`,;:()".contains(c))
        .any(|w| w.len() >= 16 && looks_like_secret(w))
}

/// 起動時に渡すツール1件
#[derive(Debug, Clone, PartialEq)]
pub struct ToolBrief {
    pub name: String,
    pub kind: ToolKind,
    pub purpose: String,
    pub usage: String,
    pub path: String,
}

/// 起動時の指示に入れる一覧（ファイルの中身は入れない）。なければ空。
pub fn tools_text(tools: &[ToolBrief]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let mut out = String::from(tr!(
        "必要なときだけ、ファイルを読むか、コマンドとして実行してください（専用のツール呼び出しはありません）。実行や読み取りの許可は、普段と同じ確認に従います。呼び方に出てくるファイル名は「ファイル」の場所のものです。OpenAPI は大きいことがあるので、必要な操作の部分だけを読んでください。\n\n",
        "Use these only when needed, by reading the file or running it as a command (there is no dedicated tool call for them). Permission to run or read follows the usual prompts. File names in “Usage” refer to the path under “File”. OpenAPI definitions can be large, so read only the parts for the operation you need.\n\n"
    ));
    for t in tools {
        out.push_str(&format!("## {}\n\n", t.name));
        let mut item = |label: &str, v: &str| {
            let v = v.trim();
            if !v.is_empty() {
                out.push_str(&trf!(
                    "- {label}：{}\n",
                    "- {label}: {}\n",
                    v.replace('\n', "\n  ")
                ));
            }
        };
        item(tr!("種類", "Kind"), t.kind.label());
        item(tr!("用途", "Purpose"), &t.purpose);
        item(tr!("呼び方", "Usage"), &t.usage);
        item(tr!("ファイル", "File"), &t.path);
        out.push('\n');
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = "openapi: 3.0.3\ninfo:\n  title: Pet Store\n  version: 1.2.0\nservers:\n  - url: https://api.example.com/v1\npaths:\n  /pets:\n    parameters: []\n    get:\n      summary: List pets\n    post:\n      operationId: createPet\n  /pets/{id}:\n    $ref: '#/x'\n    delete: {}\n";

    #[test]
    fn summarizes_openapi_yaml_and_json() {
        let a = parse_openapi(YAML).unwrap();
        assert_eq!(a.spec, "3.0.3");
        assert_eq!(a.title.as_deref(), Some("Pet Store"));
        assert_eq!(a.version.as_deref(), Some("1.2.0"));
        assert_eq!(a.servers, ["https://api.example.com/v1"]);
        assert_eq!(a.endpoint_count, 3);
        assert_eq!(
            a.endpoints[0],
            Endpoint {
                method: "GET".into(),
                path: "/pets".into(),
                summary: Some("List pets".into())
            }
        );
        assert_eq!(a.endpoints[1].summary.as_deref(), Some("createPet"));
        assert_eq!(a.endpoints[2].method, "DELETE");
        assert_eq!(a.endpoints[2].summary, None);

        let j = parse_openapi(r#"{"swagger":"2.0","info":{"title":"旧 API"},"host":"h.example","basePath":"/b","schemes":["http"],"paths":{"/a":{"get":{"summary":"x\n y"}}}}"#).unwrap();
        assert_eq!(
            (j.spec.as_str(), j.servers.as_slice()),
            ("2.0", &["http://h.example/b".to_string()][..])
        );
        assert_eq!(j.endpoints[0].summary.as_deref(), Some("x y"));
        assert_eq!(j.version, None);
    }

    #[test]
    fn missing_parts_are_null_and_other_files_are_rejected() {
        let a = parse_openapi("openapi: 3.1.0\n").unwrap();
        assert_eq!((a.title, a.version, a.endpoint_count), (None, None, 0));
        assert!(parse_openapi("name: x\n").is_err());
        assert!(parse_openapi("openapi: draft\n").is_err());
        assert!(parse_openapi("{\"openapi\":").is_err());
        assert!(parse_openapi("a: [1\n").is_err());
        assert!(parse_openapi("").is_err());
    }

    #[test]
    fn endpoints_are_capped_but_counted() {
        let mut y = String::from("openapi: 3.0.0\npaths:\n");
        for i in 0..ENDPOINTS_MAX + 3 {
            y.push_str(&format!("  /p{i}:\n    get: {{}}\n"));
        }
        let a = parse_openapi(&y).unwrap();
        assert_eq!(a.endpoint_count, ENDPOINTS_MAX + 3);
        assert_eq!(a.endpoints.len(), ENDPOINTS_MAX);
    }

    /// 別名の多重参照・深い入れ子でも、メモリとスタックを使い切らずに終わる
    #[test]
    fn hostile_yaml_is_bounded() {
        let mut bomb = String::from("openapi: 3.0.0\na0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for i in 1..40 {
            let p = i - 1;
            bomb.push_str(&format!(
                "a{i}: &a{i} [*a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}, *a{p}]\n"
            ));
        }
        assert_eq!(parse_openapi(&bomb).unwrap().spec, "3.0.0");
        let deep = format!("openapi: 3.0.0\nx:\n  {}x\n", "- ".repeat(20_000));
        let _ = parse_openapi(&deep);
        let flow = format!("openapi: 3.0.0\nx: {}\n", "[".repeat(20_000));
        assert!(parse_openapi(&flow).is_err());
        // 上限より深い所を捨てても、後ろは読む
        let n = YAML_DEPTH_MAX + 5;
        let y = format!(
            "x: {}{}\nopenapi: 3.0.0\npaths: {{/a: {{get: {{}}}}}}\n",
            "[".repeat(n),
            "]".repeat(n)
        );
        assert_eq!(parse_openapi(&y).unwrap().endpoint_count, 1);
    }

    #[test]
    fn detects_kind_from_content_and_name() {
        assert_eq!(
            detect_kind("api.yaml", YAML.as_bytes(), false),
            ToolKind::Openapi
        );
        assert_eq!(
            detect_kind("compose.yml", b"services: {}\n", false),
            ToolKind::Other
        );
        assert_eq!(
            detect_kind("deploy.py", b"print(1)", false),
            ToolKind::Script
        );
        assert_eq!(detect_kind("run", b"#!/bin/sh\n", false), ToolKind::Script);
        assert_eq!(detect_kind("tool", &[0xcf, 0xfa], true), ToolKind::Script);
        assert_eq!(
            detect_kind("schema.graphql", b"type A", false),
            ToolKind::Other
        );
        for k in [ToolKind::Script, ToolKind::Openapi, ToolKind::Other] {
            assert_eq!(ToolKind::parse(k.as_str()), Some(k));
        }
    }

    #[test]
    fn validates_fields_and_rejects_literal_secrets() {
        let (n, p, u) = validate(
            " deploy ",
            "本番へ出すとき\r\n2行目\u{7}",
            "deploy.py --token=$API_TOKEN",
        )
        .unwrap();
        assert_eq!(
            (n.as_str(), p.as_str(), u.as_str()),
            (
                "deploy",
                "本番へ出すとき\n2行目",
                "deploy.py --token=$API_TOKEN"
            )
        );
        assert!(validate("", "", "").is_err());
        assert!(validate("a\nb", "", "").is_err());
        assert!(validate(&"x".repeat(NAME_MAX + 1), "", "").is_err());
        assert!(validate("a", &"x".repeat(PURPOSE_MAX + 1), "").is_err());
        assert!(validate("a", "", &"x".repeat(USAGE_MAX + 1)).is_err());
        for s in [
            "curl -H 'Authorization: Bearer ghp_0123456789abcdef0123'",
            "x --key=sk-0123456789abcdef",
            "KEY=\"sk-0123456789abcdef\" ./x",
        ] {
            assert!(validate("a", "", s).is_err(), "{s}");
        }
        // 名前の参照や、似た語は通す
        for s in [
            "curl -H \"Authorization: Bearer $GITHUB_TOKEN\"",
            "list --page_token=abc --max-tokens=100",
            "task sk-learn",
        ] {
            assert!(validate("a", "", s).is_ok(), "{s}");
        }
    }

    #[test]
    fn tools_text_lists_paths_without_contents_in_both_languages() {
        let t = ToolBrief {
            name: "deploy".into(),
            kind: ToolKind::Script,
            purpose: "本番へ出すとき".into(),
            usage: "python3 deploy.py --env dev\npython3 deploy.py --env prd".into(),
            path: "/x/deploy.py".into(),
        };
        let ja = yoke_i18n::with_lang(yoke_i18n::Lang::Ja, || tools_text(std::slice::from_ref(&t)));
        assert!(ja.ends_with("## deploy\n\n- 種類：スクリプト\n- 用途：本番へ出すとき\n- 呼び方：python3 deploy.py --env dev\n  python3 deploy.py --env prd\n- ファイル：/x/deploy.py"), "{ja}");
        let en = yoke_i18n::with_lang(yoke_i18n::Lang::En, || {
            tools_text(&[ToolBrief {
                purpose: String::new(),
                usage: String::new(),
                ..t
            }])
        });
        assert!(
            en.ends_with("## deploy\n\n- Kind: Script\n- File: /x/deploy.py"),
            "{en}"
        );
        assert_eq!(tools_text(&[]), "");
    }
}
