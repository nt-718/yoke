//! スキルの本文に書く、資料への参照（DEC-20261226-task-orchestration）。純粋関数。
//!
//! 形は `yoke-ref:<知識の ID>`。いつ読むかは手順の文章で書き、本文は複製しない。

const PREFIX: &str = "yoke-ref:";

/// 参照している ID（書いた順・重複なし）
pub fn ids(body: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (i, _) in body.match_indices(PREFIX) {
        let id: String = body[i + PREFIX.len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !id.is_empty() && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::ids;

    #[test]
    fn finds_ids_in_order_without_duplicates() {
        let b = "表を出す直前に `yoke-ref:kn_a1` を読む。\nyoke-ref:kn-b。もう一度 yoke-ref:kn_a1、yoke-ref: は無視";
        assert_eq!(ids(b), ["kn_a1", "kn-b"]);
        assert!(ids("なし").is_empty());
    }
}
