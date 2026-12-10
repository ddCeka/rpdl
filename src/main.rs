#![allow(clippy::too_many_arguments)]
#![allow(unused, reason = "temporary")]

mod chunked;
mod cli;
mod downloader;
mod error;
mod extract;
mod network_monitor;
mod progress;
mod resume;
mod scheduler;
mod specialized;
mod task;
mod torrent;

use colored::Colorize;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(err) = crate::cli::run().await {
        eprintln!("{} {}", "Error:".red().bold(), err);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
