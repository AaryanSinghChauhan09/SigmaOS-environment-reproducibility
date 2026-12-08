#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-repro — environment fingerprint CLI.
//!
//! Usage:
//!   sigmaos-repro fingerprint          # print all facts
//!   sigmaos-repro hash                 # FNV-1a fingerprint hash
//!   sigmaos-repro compare <file>       # diff vs saved fingerprint
//!   sigmaos-repro save <file>          # save fingerprint

use environment_reproducibility as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("fingerprint");
    match cmd {
        "fingerprint" => {
            print!("{}", lib::render(&lib::fingerprint()));
            ExitCode::SUCCESS
        }
        "hash" => {
            let h = lib::hash(&lib::fingerprint());
            println!("{h:016x}");
            ExitCode::SUCCESS
        }
        "save" => {
            if args.len() < 3 {
                return ExitCode::from(2);
            }
            let t = lib::render(&lib::fingerprint());
            match std::fs::write(&args[2], &t) {
                Ok(()) => {
                    println!("saved {} facts → {}", lib::fingerprint().len(), args[2]);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{}: {e}", args[2]);
                    ExitCode::FAILURE
                }
            }
        }
        "compare" | "diff" => {
            if args.len() < 3 {
                return ExitCode::from(2);
            }
            let cur = lib::fingerprint();
            let text = match std::fs::read_to_string(&args[2]) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{}: {e}", args[2]);
                    return ExitCode::FAILURE;
                }
            };
            let saved = lib::parse(&text);
            let now: std::collections::BTreeMap<String, String> = cur
                .iter()
                .map(|f| (f.key.clone(), f.value.clone()))
                .collect();
            let d = lib::diff(&saved, &now);
            if d.is_empty() {
                println!("environments match ({} facts)", cur.len());
                ExitCode::SUCCESS
            } else {
                for (k, a, b) in &d {
                    println!("{k}: {:?} → {:?}", a, b);
                }
                println!("# {} difference(s)", d.len());
                ExitCode::FAILURE
            }
        }
        _ => {
            eprintln!("usage: sigmaos-repro <fingerprint|hash|save|compare>");
            ExitCode::from(2)
        }
    }
}
