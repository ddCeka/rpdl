use {
    crate::{
        chunked::ChunkStrategy,
        cli::commands::{
            get::GetArgs, probe::ProbeArgs, schedule::ScheduleArgs, torrent::TorrentArgs,
        },
    },
    clap::{Args, Command, Parser, Subcommand, ValueEnum},
    clap_complete::Generator,
    std::{io::Write, time::Duration},
};

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Shell {
    Bash,
    Fish,
    Zsh,
}

impl Shell {
    pub fn dynamic_init_script(self, bin: &str) -> String {
        match self {
            Shell::Bash => format!("source <(COMPLETE=bash {bin})"),
            Shell::Fish => format!("COMPLETE=fish {bin} | source"),
            Shell::Zsh => format!("source <(COMPLETE=zsh {bin})"),
        }
    }
}

impl Generator for Shell {
    fn file_name(&self, name: &str) -> String {
        match self {
            Shell::Bash => clap_complete::Shell::Bash.file_name(name),
            Shell::Fish => clap_complete::Shell::Fish.file_name(name),
            Shell::Zsh => clap_complete::Shell::Zsh.file_name(name),
        }
    }

    fn generate(&self, cmd: &Command, buf: &mut dyn Write) {
        match self {
            Shell::Bash => clap_complete::Shell::Bash.generate(cmd, buf),
            Shell::Fish => clap_complete::Shell::Fish.generate(cmd, buf),
            Shell::Zsh => clap_complete::Shell::Zsh.generate(cmd, buf),
        }
    }
}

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

    #[command(flatten)]
    pub global: GlobalOptions,

    #[cfg(feature = "genreadme")]
    #[arg(long = "genreadme", hide = true)]
    pub markdown_help: bool,
}

#[derive(Args, Debug, Clone)]
#[command(next_help_heading = "Global Options")]
pub struct GlobalOptions {
    #[arg(
        short,
        long,
        global = true,
        conflicts_with = "quiet",
        help = "Verbose output"
    )]
    pub verbose: bool,

    #[arg(
        short,
        long,
        global = true,
        conflicts_with = "verbose",
        help = "Errors only"
    )]
    pub quiet: bool,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    #[command(
        about = "Download URLs, batch lists, GitHub, or resume state",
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

    #[command(
        about = "Generate shell completions (static or dynamic)",
        alias = "comp"
    )]
    Completions {
        #[arg(value_enum, help = "Target shell (bash, fish, zsh)")]
        shell: Shell,

        #[arg(long, help = "Output dynamic completion hook")]
        dynamic: bool,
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
        value_name = "SEC",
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
