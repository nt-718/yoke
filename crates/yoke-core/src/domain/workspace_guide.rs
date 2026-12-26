//! 作業場所の案内（DEC-20261203-try-on-main-clone）：セッションの起動時に、役割の指示などと一緒に渡す短い文。
//! - 本線のクローン（それを含む基準フォルダも）：ファイルを変更する前に、yoke-cli で作業フォルダ（worktree）を作る案を出す。
//! - 作業フォルダ（worktree）：本線のクローンでしか動かないテスト（docker など）は、yoke-cli main-test で本線へ持ち込んで試し、戻す。
//!
//! 文はエージェントへの指示なので、判定には使わない。Gitのリポジトリがない場所では渡さない。

use yoke_i18n::{tr, trf};

/// セッションの作業場所。
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// 本線のクローン。repos はプロジェクトのリポジトリの名前（propose work の --repo に渡す）
    MainClone {
        display: String,
        branch: Option<String>,
        project_id: String,
        repos: Vec<String>,
    },
    /// 作業フォルダ。target は yoke-cli に渡す対象（`run:<ID>`）、repos は複数あるときのリポジトリの名前（--repo）
    WorkFolder {
        display: String,
        target: String,
        repos: Vec<String>,
    },
}

fn shell_word(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

pub fn text(place: &Place) -> String {
    let mut out = String::from(tr!("# 作業場所（yoke）\n\n", "# Working place (yoke)\n\n"));
    match place {
        Place::MainClone {
            display,
            branch,
            project_id,
            repos,
        } => {
            let at = match branch {
                Some(b) => trf!("{}（ブランチ {}）", "{} (branch {})", display, b),
                None => display.clone(),
            };
            out.push_str(&trf!(
                "このセッションは本線のクローン {} で動いています。本線は、ほかの作業や docker などのテストの環境と共有しています。\n\n",
                "This session runs in the main clone {}. The main clone is shared with other work and with test environments such as docker.\n\n",
                at
            ));
            out.push_str(tr!(
                "- 調べる・読む・質問に答えるだけなら、ここで続けてください。\n",
                "- If you only investigate, read, or answer questions, continue here.\n"
            ));
            let repo_arg = match repos.as_slice() {
                [one] => format!("--repo {}", shell_word(one)),
                _ => tr!("--repo <名前>", "--repo <name>").to_string(),
            };
            out.push_str(&trf!(
                "- ファイルを変更する作業なら、変更する前に作業フォルダ（git worktree）を用意してください。本線で編集・コミット・ブランチの切り替えをしないでください。\n  `yoke-cli propose work --project {} {} --branch <新しいブランチ名> --title \"<タスク名>\" --objective-file - --reason \"<理由>\"`\n  依頼文は標準入力で渡します（頼まれたこと・ここまでに分かったこと・次にすること）。人が画面で確かめて作ると、作業フォルダで新しいセッションが始まります。案を出したら、このセッションでは変更せずに、そのことを伝えて止まってください。\n",
                "- If the work changes files, prepare a working folder (git worktree) before changing anything. Don't edit, commit, or switch branches in the main clone.\n  `yoke-cli propose work --project {} {} --branch <new-branch-name> --title \"<task name>\" --objective-file - --reason \"<reason>\"`\n  Pass the request on stdin (what was asked, what you have found, what to do next). Once a person reviews and creates it on screen, a new session starts in the working folder. After proposing, don't change anything in this session; say so and stop.\n",
                shell_word(project_id),
                repo_arg
            ));
            if repos.len() > 1 {
                out.push_str(&trf!(
                    "  リポジトリ: {}（変更するものを --repo で指定。複数可）\n",
                    "  Repositories: {} (pass the ones you change with --repo; repeatable)\n",
                    repos.join(", ")
                ));
            }
            out.push_str(tr!(
                "- 人が「ここで直して」とはっきり頼んだときは、それに従ってください。\n",
                "- If a person explicitly asks you to make the change here, do so.\n"
            ));
        }
        Place::WorkFolder {
            display,
            target,
            repos,
        } => {
            let repo_arg = match repos.as_slice() {
                [] => String::new(),
                [one] => format!(" --repo {}", shell_word(one)),
                _ => tr!(" --repo <名前>", " --repo <name>").to_string(),
            };
            let t = shell_word(target);
            out.push_str(&trf!(
                "このセッションは作業フォルダ（git worktree）{} で動いています。本線のクローンは直接変更しないでください。\n\n",
                "This session runs in a working folder (git worktree) {}. Don't change the main clone directly.\n\n",
                display
            ));
            out.push_str(&trf!(
                "docker など、本線のクローンでしか動かないテストをするときは:\n1. `yoke-cli main-test start {t}{r}` で、この作業フォルダの今の状態（未コミット・未追跡を含む。コミットは不要）を本線のクローンへ持ち込む（人の確認が出ることがあります）\n2. 本線のクローンでテストを実行する。直すときは、この作業フォルダで直してから 1 をやり直す（本線では直さない）\n3. 終わったら `yoke-cli main-test end {t}{r}` で本線を元のブランチへ戻す（`yoke-cli main-test status {t}{r}` で状態を確かめられます）\n",
                "For tests that only run in the main clone, such as docker:\n1. Run `yoke-cli main-test start {t}{r}` to bring this working folder's current state (including uncommitted and untracked changes; no commit needed) into the main clone (a person may be asked to confirm)\n2. Run the tests in the main clone. To fix something, fix it in this working folder and repeat step 1 (don't fix it in the main clone)\n3. When done, run `yoke-cli main-test end {t}{r}` to put the main clone back on its original branch (`yoke-cli main-test status {t}{r}` shows the state)\n",
                t = t,
                r = repo_arg
            ));
            if repos.len() > 1 {
                out.push_str(&trf!(
                    "リポジトリ: {}\n",
                    "Repositories: {}\n",
                    repos.join(", ")
                ));
            }
        }
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_clone_asks_for_a_working_folder_before_changes() {
        let t = text(&Place::MainClone {
            display: "~/dev/main/app".into(),
            branch: Some("main".into()),
            project_id: "prj_1".into(),
            repos: vec!["app".into()],
        });
        assert!(
            t.contains("yoke-cli propose work --project prj_1 --repo app --branch"),
            "{t}"
        );
        assert!(t.contains("main"));
        let many = text(&Place::MainClone {
            display: "~/dev/main".into(),
            branch: None,
            project_id: "prj_1".into(),
            repos: vec!["app".into(), "infra".into()],
        });
        assert!(many.contains("app, infra"), "{many}");
    }

    #[test]
    fn work_folder_explains_main_test_with_its_target() {
        let t = text(&Place::WorkFolder {
            display: "~/dev/worktrees/x".into(),
            target: "run:run_1".into(),
            repos: vec![],
        });
        assert!(t.contains("yoke-cli main-test start run:run_1`"), "{t}");
        assert!(t.contains("yoke-cli main-test end run:run_1`"), "{t}");
        let multi = text(&Place::WorkFolder {
            display: "~/dev/worktrees/x".into(),
            target: "run:run_1".into(),
            repos: vec!["my app".into(), "infra".into()],
        });
        assert!(multi.contains("--repo <"), "{multi}");
        let one = text(&Place::WorkFolder {
            display: "x".into(),
            target: "run:r".into(),
            repos: vec!["my app".into()],
        });
        assert!(
            one.contains("main-test start run:r --repo 'my app'`"),
            "{one}"
        );
    }
}
