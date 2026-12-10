use {
    crate::{
        chunked::{ChunkStrategy, ChunkedDownload, ChunkedDownloadConfig},
        cli::{
            context::CliContext,
            utils::{path_to_str, print_network_metrics},
        },
        error::Result,
        progress::ProgressConfig,
    },
    clap::Args,
    colored::*,
    std::time::Instant,
};

#[derive(Args, Debug)]
pub struct ProbeArgs {
    #[arg(help = "URL to benchmark")]
    pub url: String,

    #[arg(
        short,
        long,
        default_value = "5",
        help = "Number of test chunks to download"
    )]
    pub samples: usize,
}

pub async fn handle(args: ProbeArgs, ctx: &CliContext) -> Result<()> {
    ctx.info(format!(
        "{}\n  URL: {}\n  Samples: {}\n",
        "Testing connection and gathering metrics...".cyan(),
        args.url,
        args.samples
    ));

    let config = ChunkedDownloadConfig::new()
        .chunk_size(1024 * 1024)
        .max_concurrent_chunks(args.samples)
        .strategy(ChunkStrategy::Smart)
        .progress_config(ProgressConfig::new().with_enabled(!ctx.verbose && !ctx.quiet));

    let downloader = ChunkedDownload::new(config)?;
    let temp_file = std::env::temp_dir().join(format!("rpdl_probe_{}.tmp", std::process::id()));

    let start = Instant::now();
    let result = downloader
        .download(&args.url, path_to_str(&temp_file)?)
        .await;

    tokio::fs::remove_file(&temp_file).await.ok();

    match result {
        Ok(_) => {
            let elapsed = start.elapsed();
            let metrics = downloader.get_network_metrics().await;

            println!("\n{}", "Connection Test Results:".green().bold());
            println!("  Time: {:?}", elapsed);
            print_network_metrics(&metrics);

            let quality = if metrics.bandwidth_bps > 50_000_000.0 {
                "Excellent"
            } else if metrics.bandwidth_bps > 10_000_000.0 {
                "Good"
            } else if metrics.bandwidth_bps > 1_000_000.0 {
                "Fair"
            } else {
                "Poor"
            };

            println!(
                "\n{} {}",
                "Connection Quality:".yellow(),
                quality.green().bold()
            );
        }
        Err(e) => {
            eprintln!("\n{} {}", "Probe failed:".red(), e);
        }
    }

    Ok(())
}
