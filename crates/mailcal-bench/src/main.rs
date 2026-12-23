//! Times the mail list of the product core over seeded mailboxes, without a client.
//!
//! `README.md` says what each cell measures; `scripts/dev/list-baseline.py` runs a campaign.
//! Every command prints one line of JSON.

use std::{path::PathBuf, process::ExitCode};

use serde_json::{Value, json};

mod allocations;
mod cells;
mod change;
mod counts;
mod mailbox;
mod memory;
mod server;
mod shape;
mod store;
#[cfg(test)]
mod tests;

use allocations::Allocations;
use cells::Cell;
use shape::Shape;
use store::{DATASET, Failure, Seeded};

const USAGE: &str = "usage:
  mailcal-bench describe
  mailcal-bench seed <dir> <shape> <reported|absent> <YYYY-MM-DD>
  mailcal-bench run <dir> <cell>
  mailcal-bench restore <dir>";

/// The stack a client's blocking call into the core runs on.
const CALL_STACK: usize = 16 * 1024 * 1024;
/// The stack of the runtime's workers in a client.
const WORKER_STACK: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let call = std::thread::Builder::new()
        .stack_size(CALL_STACK)
        .spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_stack_size(WORKER_STACK)
                .build()?
                .block_on(answer(&args))
        })
        .expect("a thread");
    match call.join() {
        Ok(Ok(line)) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Ok(Err(failure)) => {
            eprintln!("{failure}");
            ExitCode::FAILURE
        }
        // The panic has printed itself.
        Err(_) => ExitCode::FAILURE,
    }
}

async fn answer(args: &[String]) -> Result<Value, Failure> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["describe"] => Ok(json!({
            "dataset": DATASET,
            "shapes": Shape::NAMES,
            "cells": Cell::ALL.map(|(name, _)| name),
            "optimised": !cfg!(debug_assertions),
            "counts_allocations": Allocations::COUNTED,
            "architecture": std::env::consts::ARCH,
        })),
        ["seed", dir, shape, counts, day] => {
            let dir = PathBuf::from(dir);
            let counts = match counts {
                "reported" => true,
                "absent" => false,
                other => return Err(format!("counts are reported or absent, not {other}").into()),
            };
            std::fs::create_dir_all(&dir)?;
            Ok(serde_json::to_value(
                store::seed(&dir, shape, counts, day).await?,
            )?)
        }
        ["run", dir, cell] => {
            let dir = PathBuf::from(dir);
            let cell = Cell::named(cell).ok_or_else(|| format!("no cell {cell}"))?;
            let seeded = Seeded::read(&dir)?;
            Ok(serde_json::to_value(
                cells::run(&dir, cell, || seeded.change()).await?,
            )?)
        }
        ["restore", dir] => {
            let dir = PathBuf::from(dir);
            let change = Seeded::read(&dir)?.change()?;
            cells::restore(&dir, &change).await?;
            Ok(json!({ "restored": true }))
        }
        _ => Err(USAGE.into()),
    }
}
