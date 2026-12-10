use {
    crate::{
        cli::{context::CliContext, utils::app_config_dir},
        error::{DownloadError, Result},
        scheduler::{RepeatPattern, ScheduledDownload, Scheduler},
    },
    clap::{Args, Subcommand, ValueEnum, ValueHint},
    clap_complete::engine::{ArgValueCompleter, CompletionCandidate, PathCompleter},
    colored::Colorize,
    jiff::Timestamp,
    std::{ffi::OsStr, path::PathBuf},
};

#[derive(Args, Debug)]
pub struct ScheduleArgs {
    #[command(subcommand)]
    pub action: ScheduleAction,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum RepeatArg {
    Hourly,
    Daily,
    Weekly,
    Monthly,
}

impl From<RepeatArg> for RepeatPattern {
    fn from(r: RepeatArg) -> Self {
        match r {
            RepeatArg::Hourly => RepeatPattern::Hourly,
            RepeatArg::Daily => RepeatPattern::Daily,
            RepeatArg::Weekly => RepeatPattern::Weekly,
            RepeatArg::Monthly => RepeatPattern::Monthly,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ScheduleAction {
    #[command(about = "Add a new scheduled download", alias = "a")]
    Add {
        #[arg(help = "Unique ID for this scheduled download")]
        id: String,

        #[arg(value_hint = ValueHint::Url, help = "URL to download")]
        url: String,

        #[arg(
            short,
            long,
            value_hint = ValueHint::AnyPath,
            add = ArgValueCompleter::new(PathCompleter::any()),
            help = "Output path"
        )]
        output: PathBuf,

        #[arg(long, help = "Schedule time (RFC3339 format)")]
        at: String,

        #[arg(long, value_enum, help = "Repeat interval")]
        repeat: Option<RepeatArg>,
    },

    #[command(about = "List all scheduled downloads", alias = "l")]
    List,

    #[command(about = "Remove a scheduled download", alias = "rm")]
    Remove {
        #[arg(
            help = "ID of scheduled download to remove",
            add = ArgValueCompleter::new(complete_schedule_ids)
        )]
        id: String,
    },

    #[command(about = "Start the scheduler daemon")]
    Start,

    #[command(about = "Enable or disable a scheduled download", alias = "tog")]
    Toggle {
        #[arg(
            help = "ID of scheduled download",
            add = ArgValueCompleter::new(complete_schedule_ids)
        )]
        id: String,

        #[arg(long, help = "Set enabled state")]
        enable: bool,
    },
}

fn complete_schedule_ids(current: &OsStr) -> Vec<CompletionCandidate> {
    let prefix = current.to_string_lossy();
    let schedule_file = app_config_dir().join("schedule.json");

    let Ok(raw) = std::fs::read_to_string(schedule_file) else {
        return Vec::new();
    };
    let Ok(items) = serde_json::from_str::<Vec<ScheduledDownload>>(&raw) else {
        return Vec::new();
    };

    items
        .into_iter()
        .filter(|item| item.id.starts_with(prefix.as_ref()))
        .map(|item| CompletionCandidate::new(item.id).help(Some(item.url.into())))
        .collect()
}

pub async fn handle(args: ScheduleArgs, ctx: &CliContext) -> Result<()> {
    let schedule_file = app_config_dir().join("schedule.json");
    let scheduler = Scheduler::new(schedule_file);
    scheduler.load_from_disk().await?;

    match args.action {
        ScheduleAction::Add {
            id,
            url,
            output,
            at,
            repeat,
        } => {
            let scheduled_time: Timestamp = at
                .parse()
                .map_err(|e| DownloadError::InvalidUrl(format!("Invalid RFC3339 time: {e}")))?;

            let download = ScheduledDownload {
                id: id.clone(),
                url,
                output_path: output,
                scheduled_time,
                repeat: repeat.map(Into::into),
                enabled: true,
                last_run: None,
                next_run: None,
                download_config: None,
            };

            scheduler.add(download).await?;
            ctx.info(format!("{} {}", "✓ Scheduled:".green(), id));
        }

        ScheduleAction::List => {
            let downloads = scheduler.list().await;
            if downloads.is_empty() {
                ctx.info("No scheduled downloads");
            } else {
                println!("\n{}", "Scheduled Downloads:".cyan().bold());
                for dl in downloads {
                    let status = if dl.enabled { "enabled" } else { "disabled" };
                    println!("\n  ID: {}", dl.id.green());
                    println!("  URL: {}", dl.url);
                    println!("  Output: {}", dl.output_path.display());
                    println!("  Status: {status}");
                    if let Some(next) = dl.next_run {
                        println!("  Next run: {next}");
                    }
                }
            }
        }

        ScheduleAction::Remove { id } => {
            if scheduler.remove(&id).await? {
                ctx.info(format!("{} {}", "✓ Removed:".green(), id));
            } else {
                eprintln!("{} {}", "✗ Not found:".red(), id);
            }
        }

        ScheduleAction::Start => {
            ctx.info("Starting scheduler...".cyan());
            scheduler.start().await?;
            ctx.info("Scheduler running. Press Ctrl+C to stop.".yellow());

            tokio::signal::ctrl_c().await?;
            scheduler.stop().await;
            ctx.info(format!("\n{}", "Scheduler stopped.".yellow()));
        }

        ScheduleAction::Toggle { id, enable } => {
            if scheduler.enable(&id, enable).await? {
                let status = if enable { "enabled" } else { "disabled" };
                ctx.info(format!("{} {} {}", "✓".green(), id, status));
            } else {
                eprintln!("{} {}", "✗ Not found:".red(), id);
            }
        }
    }

    Ok(())
}
