//! yoke-cli: 起動中の yoke を制御ソケット経由でスクリプト・AIから操作する（docs/15-cli-control-plan.md）。
//! 本体と同じ検証・版管理・イベントを通るよう、要求を送るだけで判断は本体が行う。ファイルはこのコマンドが読み書きし、
//! 本体へは内容だけを渡す（本体に任意のファイルを読ませない）。

mod client;
mod output;

use clap::{Args, Parser, Subcommand, ValueEnum};
use client::CallError;
use output::{kv, s, table, time};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use yoke_i18n::{tr, tr_raw, trf};

// 確認待ち（最大300秒）を含めた、1要求の応答を待つ上限
const CALL_TIMEOUT: Duration = Duration::from_secs(330);

mod args;
mod commands;
mod display;
use args::*;
use commands::execute;

enum Fail {
    Local(String),
    Call(CallError),
}

impl From<CallError> for Fail {
    fn from(e: CallError) -> Self {
        Fail::Call(e)
    }
}

type Printer = fn(&Value);

fn call(method: &str, params: Value) -> Result<Value, Fail> {
    Ok(client::call(method, params, CALL_TIMEOUT)?)
}

fn exit_code_of(code: &str) -> u8 {
    match code {
        "CONFLICT" => 2,
        "NOT_FOUND" => 4,
        "DENIED" => 5,
        _ => 1,
    }
}

fn print_json(v: &Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
    );
}

fn report(f: Fail, json_out: bool) -> ExitCode {
    let (error, exit) = match f {
        Fail::Local(m) => (
            json!({ "code": "VALIDATION", "message": m, "retryable": false }),
            1,
        ),
        Fail::Call(CallError::Connect { socket, reason }) => (
            json!({
                "code": "UNAVAILABLE",
                "message": trf!("yoke に接続できません。yoke を起動してください（{}: {reason}）", "Can't connect to yoke. Start yoke ({}: {reason})", socket.display()),
                "retryable": true,
            }),
            3,
        ),
        Fail::Call(CallError::App(e)) => {
            let exit = exit_code_of(e["code"].as_str().unwrap_or(""));
            (e, exit)
        }
    };
    if json_out {
        print_json(&json!({ "ok": false, "error": error }));
    } else {
        eprintln!(
            "{}",
            trf!(
                "エラー（{}）: {}",
                "Error ({}): {}",
                error["code"].as_str().unwrap_or("?"),
                error["message"].as_str().unwrap_or("")
            )
        );
    }
    ExitCode::from(exit)
}

fn main() -> ExitCode {
    // --help の文言もこの言語で作る
    yoke_i18n::set_lang(client::language());
    let cli = Cli::parse();
    match execute(cli.cmd) {
        Ok((data, printer)) => {
            if cli.json {
                print_json(&json!({ "ok": true, "data": data }));
            } else {
                printer(&data);
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, cli.json),
    }
}

// ---- 人向けの表示 ----
