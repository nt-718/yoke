use super::*;

/// Claude Code の structuredPatch（unified diff のハンク）を行に展開する
pub fn structured_patch(v: &Value) -> Option<Vec<DiffLine>> {
    let hunks = v.as_array()?;
    if hunks.is_empty() {
        return None;
    }
    let mut out = vec![];
    for h in hunks {
        let mut old_no = h.get("oldStart").and_then(Value::as_u64).unwrap_or(1) as u32;
        let mut new_no = h.get("newStart").and_then(Value::as_u64).unwrap_or(1) as u32;
        out.push(DiffLine {
            tag: "@".into(),
            text: format!(
                "@@ -{},{} +{},{} @@",
                old_no,
                h.get("oldLines").and_then(Value::as_u64).unwrap_or(0),
                new_no,
                h.get("newLines").and_then(Value::as_u64).unwrap_or(0)
            ),
            old_no: None,
            new_no: None,
        });
        for l in h
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let l = l.as_str().unwrap_or("");
            let (tag, text) = match l.chars().next() {
                Some('+') => ("+", &l[1..]),
                Some('-') => ("-", &l[1..]),
                Some(' ') => (" ", &l[1..]),
                _ => (" ", l),
            };
            let (o, n) = match tag {
                "+" => {
                    new_no += 1;
                    (None, Some(new_no - 1))
                }
                "-" => {
                    old_no += 1;
                    (Some(old_no - 1), None)
                }
                _ => {
                    old_no += 1;
                    new_no += 1;
                    (Some(old_no - 1), Some(new_no - 1))
                }
            };
            out.push(DiffLine {
                tag: tag.into(),
                text: text.to_string(),
                old_no: o,
                new_no: n,
            });
            if out.len() >= MAX_DIFF_LINES {
                return Some(out);
            }
        }
    }
    Some(out)
}

pub(super) fn replace_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let mut out = vec![];
    for l in old.lines() {
        out.push(DiffLine {
            tag: "-".into(),
            text: l.to_string(),
            old_no: None,
            new_no: None,
        });
    }
    for l in new.lines() {
        out.push(DiffLine {
            tag: "+".into(),
            text: l.to_string(),
            old_no: None,
            new_no: None,
        });
    }
    out.truncate(MAX_DIFF_LINES);
    out
}

pub(super) fn whole_file_diff(content: &str) -> Vec<DiffLine> {
    content
        .lines()
        .take(MAX_DIFF_LINES)
        .enumerate()
        .map(|(i, l)| DiffLine {
            tag: "+".into(),
            text: l.to_string(),
            old_no: None,
            new_no: Some(i as u32 + 1),
        })
        .collect()
}

pub(super) fn count_diff(d: &[DiffLine]) -> (u32, u32) {
    d.iter().fold((0, 0), |(a, r), l| match l.tag.as_str() {
        "+" => (a + 1, r),
        "-" => (a, r + 1),
        _ => (a, r),
    })
}
