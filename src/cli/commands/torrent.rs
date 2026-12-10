use {
    crate::{
        cli::{context::CliContext, utils::humanize_bytes},
        error::Result,
        torrent::TorrentDownloader,
    },
    clap::{Args, ValueHint},
    clap_complete::engine::{ArgValueCompleter, PathCompleter},
    colored::Colorize,
    std::path::PathBuf,
};

#[derive(Args, Debug)]
pub struct TorrentArgs {
    #[arg(
        value_hint = ValueHint::FilePath,
        add = ArgValueCompleter::new(PathCompleter::file().filter(|p| {
            p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("torrent"))
        })),
        help = "Torrent file path, URL, or magnet link"
    )]
    pub source: String,

    #[arg(
        short,
        long,
        value_hint = ValueHint::DirPath,
        add = ArgValueCompleter::new(PathCompleter::dir()),
        help = "Output directory"
    )]
    pub output: Option<PathBuf>,

    #[arg(short, long, help = "Inspect torrent metadata without downloading")]
    pub info: bool,

    #[arg(long, help = "Select specific files (regex pattern)")]
    pub select: Option<String>,

    #[arg(long, help = "List files without downloading")]
    pub list_only: bool,

    #[arg(long, help = "Disable progress display")]
    pub no_progress: bool,
}

pub async fn handle(args: TorrentArgs, ctx: &CliContext) -> Result<()> {
    let download_dir = args.output.unwrap_or_else(|| PathBuf::from("."));

    if args.info {
        let downloader = TorrentDownloader::new(download_dir).await?;
        let info = downloader.get_info(&args.source).await?;

        println!("\n{}", "Torrent Information:".cyan().bold());
        println!("  Name: {}", info.name);
        println!("  Total size: {}", humanize_bytes(info.total_size));
        println!("  Files: {}", info.files.len());

        if ctx.verbose {
            println!("\n{}", "Files:".yellow());
            for (idx, file) in info.files.iter().enumerate() {
                println!("  [{}] {} ({})", idx, file.name, humanize_bytes(file.size));
            }
        }
        return Ok(());
    }

    tokio::fs::create_dir_all(&download_dir).await?;
    let downloader = TorrentDownloader::new(download_dir.clone()).await?;

    downloader
        .download_from_url(
            &args.source,
            Some(download_dir),
            args.list_only,
            args.select,
            ctx.show_progress(args.no_progress),
        )
        .await?;

    Ok(())
}
