//! 本線で試す（DEC-20261203-try-on-main-clone）：作業フォルダ（git worktree）の今の状態を、本線のクローンへ一時的に持ち込み、
//! 終わったら本線を元のブランチへ戻す。docker などの環境が本線のクローンに結び付いていて、
//! worktree ではテストできない場合のため。
//!
//! ここでは本線の状態と記録から「持ち込めるか・戻せるか」だけを決める（純粋関数）。
//! 本線を書き換えるのは、未コミット・未追跡の変更がなく、進行中の merge・rebase などがないときだけ。
//! 持ち込んだ後に本線で変更されたものがあれば、戻さずに止める（変更を失わせない）。

use yoke_i18n::{tr, trf};

/// 本線のクローンの今の状態。
#[derive(Debug, Clone, Default)]
pub struct MainState {
    pub head: Option<String>,
    pub branch: Option<String>,
    /// 未コミットの変更・未追跡のファイル（無視されたものを除く）の数
    pub dirty: usize,
    /// 進行中の操作（merge・rebase など）
    pub operation: Option<&'static str>,
}

/// 持ち込んだときの記録。
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// 持ち込んだ状態（本線のHEADにしたコミット）
    pub snapshot: String,
    /// 戻すブランチ（持ち込む前が detached なら None）
    pub return_branch: Option<String>,
    /// 持ち込む前のHEAD
    pub return_commit: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Start {
    /// 初めて持ち込む（本線の今のブランチを記録する）
    Fresh,
    /// 持ち込んだ状態のまま、新しい状態に置き換える（戻す先の記録は最初のものを使う）
    Refresh,
    Blocked(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// 元のブランチ（またはコミット）へ戻す
    Restore,
    /// 本線が持ち込んだ状態から別の所へ移っている。本線には触れず、記録だけを消せる
    Moved,
    Blocked(Vec<String>),
}

fn common_blockers(main: &MainState) -> Vec<String> {
    let mut out = vec![];
    if let Some(op) = main.operation {
        out.push(trf!(
            "本線のクローンで {} が途中です",
            "A {} is in progress in the main clone",
            op
        ));
    }
    if main.head.is_none() {
        out.push(
            tr!(
                "本線のクローンにコミットがありません",
                "The main clone has no commits"
            )
            .into(),
        );
    }
    out
}

/// 持ち込めるか。rec は本線の今の記録（なければ None）。
pub fn start(main: &MainState, rec: Option<&Record>) -> Start {
    let mut why = common_blockers(main);
    if main.dirty > 0 {
        why.push(match rec {
            Some(_) => trf!(
                "持ち込んだ後に本線のクローンで変更されたファイルが{}件あります（作業フォルダで直してから持ち込んでください）",
                "{} files were changed in the main clone after bringing the work in (make the change in the working folder, then bring it in again)",
                main.dirty
            ),
            None => trf!(
                "本線のクローンに未コミットの変更・未追跡のファイルが{}件あります",
                "The main clone has {} uncommitted or untracked files",
                main.dirty
            ),
        });
    }
    if let Some(r) = rec
        && main.head.as_deref() != Some(r.snapshot.as_str())
    {
        why.push(tr!(
            "本線のクローンが、持ち込んだ状態から別のコミット・ブランチへ移っています。先に「本線を戻す」で記録を片付けてください",
            "The main clone has moved away from the state that was brought in. Use Restore main first to clear the record"
        ).into());
    }
    if !why.is_empty() {
        return Start::Blocked(why);
    }
    if rec.is_some() {
        Start::Refresh
    } else {
        Start::Fresh
    }
}

/// 戻せるか。
pub fn end(main: &MainState, rec: &Record) -> End {
    if main.head.as_deref() != Some(rec.snapshot.as_str()) {
        return End::Moved;
    }
    let mut why = common_blockers(main);
    if main.dirty > 0 {
        why.push(trf!(
            "持ち込んだ後に本線のクローンで変更されたファイルが{}件あります。作業フォルダへ移すか、元に戻してから戻してください",
            "{} files were changed in the main clone after bringing the work in. Move them to the working folder or undo them, then restore",
            main.dirty
        ));
    }
    if why.is_empty() {
        End::Restore
    } else {
        End::Blocked(why)
    }
}

/// 持ち込みのコミットのメッセージ（本線の reflog・履歴に出る）。
pub fn snapshot_message(branch: Option<&str>, source: &str) -> String {
    match branch {
        Some(b) => format!("yoke: main test of {b} ({source})"),
        None => format!("yoke: main test ({source})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(head: &str, branch: Option<&str>) -> MainState {
        MainState {
            head: Some(head.into()),
            branch: branch.map(str::to_string),
            dirty: 0,
            operation: None,
        }
    }
    fn rec(snapshot: &str) -> Record {
        Record {
            snapshot: snapshot.into(),
            return_branch: Some("main".into()),
            return_commit: "c0".into(),
        }
    }

    #[test]
    fn starts_only_from_a_clean_main_clone() {
        assert_eq!(start(&clean("c0", Some("main")), None), Start::Fresh);
        let dirty = MainState {
            dirty: 2,
            ..clean("c0", Some("main"))
        };
        assert!(matches!(start(&dirty, None), Start::Blocked(w) if w.len() == 1));
        let merging = MainState {
            operation: Some("merge"),
            ..clean("c0", Some("main"))
        };
        assert!(matches!(start(&merging, None), Start::Blocked(_)));
        let empty = MainState::default();
        assert!(matches!(start(&empty, None), Start::Blocked(_)));
    }

    #[test]
    fn refreshes_while_the_brought_in_state_is_untouched() {
        assert_eq!(start(&clean("s1", None), Some(&rec("s1"))), Start::Refresh);
        // 本線で直された・別の所へ移った
        let edited = MainState {
            dirty: 1,
            ..clean("s1", None)
        };
        assert!(matches!(
            start(&edited, Some(&rec("s1"))),
            Start::Blocked(_)
        ));
        assert!(matches!(
            start(&clean("other", Some("main")), Some(&rec("s1"))),
            Start::Blocked(_)
        ));
    }

    #[test]
    fn restores_only_when_nothing_changed_in_main() {
        assert_eq!(end(&clean("s1", None), &rec("s1")), End::Restore);
        let edited = MainState {
            dirty: 3,
            ..clean("s1", None)
        };
        assert!(matches!(end(&edited, &rec("s1")), End::Blocked(w) if w.len() == 1));
        // 人が本線を別のブランチへ切り替えた：本線には触れない
        assert_eq!(end(&clean("c9", Some("develop")), &rec("s1")), End::Moved);
    }

    #[test]
    fn message_names_the_branch() {
        assert_eq!(
            snapshot_message(Some("feat/x"), "app"),
            "yoke: main test of feat/x (app)"
        );
        assert_eq!(snapshot_message(None, "app"), "yoke: main test (app)");
    }
}
