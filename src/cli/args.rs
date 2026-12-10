use {
    crate::{
        chunked::ChunkStrategy,
        cli::commands::{
            get::GetArgs, probe::ProbeArgs, schedule::ScheduleArgs, torrent::TorrentArgs,
        },
    },
    clap::{Args, Parser, Subcommand, ValueEnum},
    clap_complete::Shell,
    std::time::Duration,
};

#[derive(Parser, Debug)]
#[command(
    name = "rpdl",
    version,
    author,
    about = "Fast, multi-threaded download manager",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Shorthand for `rpdl get <TARGETS...>`
    #[command(flatten)]
    pub default_get: GetArgs,

    #[arg(
        short,
        long,
        global = true,
        conflicts_with = "quiet",
        help = "Enable verbose output"
    )]
    pub verbose: bool,

    #[arg(
        short,
        long,
        global = true,
        conflicts_with = "verbose",
        help = "Suppress non-error output"
    )]
    pub quiet: bool,

    #[arg(long = "genreadme", hide = true)]
    pub markdown_help: bool,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    #[command(
        about = "Download files from URLs, batch lists, GitHub, or resume state",
        alias = "dl"
    )]
    Get(GetArgs),

    #[command(about = "Download or inspect a torrent / magnet link", alias = "t")]
    Torrent(TorrentArgs),

    #[command(about = "Manage scheduled downloads", alias = "sched")]
    Schedule(ScheduleArgs),

    #[command(
        about = "Benchmark connection speed and network metrics",
        alias = "bench"
    )]
    Probe(ProbeArgs),

    #[command(about = "Generate shell completions", alias = "comp")]
    Completions {
        #[arg(value_enum, help = "Target shell")]
        shell: Shell,
    },
}

#[derive(Args, Debug, Clone)]
pub struct CommonDownloadArgs {
    #[arg(long, help = "Disable progress bars")]
    pub no_progress: bool,

    #[arg(
        short,
        long,
        default_value = "30",
        value_parser = parse_duration_secs,
        help = "Timeout in seconds"
    )]
    pub timeout: Duration,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StrategyArg {
    Simple,
    Smart,
}

impl From<StrategyArg> for ChunkStrategy {
    fn from(arg: StrategyArg) -> Self {
        match arg {
            StrategyArg::Simple => ChunkStrategy::Simple,
            StrategyArg::Smart => ChunkStrategy::Smart,
        }
    }
}

pub fn parse_size_mb(s: &str) -> Result<u64, String> {
    s.parse::<u64>()
        .map(|mb| mb * 1024 * 1024)
        .map_err(|_| format!("Invalid size in MB: {s}"))
}

pub fn parse_duration_secs(s: &str) -> Result<Duration, String> {
    s.parse::<u64>()
        .map(Duration::from_secs)
        .map_err(|_| format!("Invalid duration in seconds: {s}"))
}
