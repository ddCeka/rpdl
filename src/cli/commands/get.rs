use {
    crate::{
        chunked::{ChunkedDownload, ChunkedDownloadConfig},
        cli::{
            args::{CommonDownloadArgs, StrategyArg, parse_size_mb},
            context::CliContext,
            utils::{filename_from_url, path_to_str, print_network_metrics},
        },
        downloader::Downloader,
        error::{DownloadError, Result},
        progress::ProgressConfig,
        resume::DownloadState,
        specialized::SpecializedDownloaderManager,
        task::DownloadTask,
    },
    clap::{Args, ValueHint},
    clap_complete::engine::{
        ArgValueCompleter, CompletionCandidate, PathCompleter, ValueCompleter,
    },
    colored::*,
    std::{
        ffi::OsStr,
        path::{Path, PathBuf},
        time::Instant,
    },
};

const STATE_SUFFIX: &str = ".rpdl.state";

#[derive(Args, Debug, Clone)]
#[command(max_term_width = 80)]
pub struct GetArgs {
    #[arg(
        value_hint = ValueHint::AnyPath,
        add = ArgValueCompleter::new(complete_targets),
        help = "URL(s), batch file, or `gh:owner/repo`"
    )]
    pub targets: Vec<String>,

    #[arg(
        short,
        long,
        value_name = "PATH",
        value_hint = ValueHint::AnyPath,
        add = ArgValueCompleter::new(PathCompleter::any()),
        help = "Output file or directory"
    )]
    pub output: Option<PathBuf>,

    #[arg(
        long,
        conflicts_with = "no_resume",
        help = "Resume interrupted download"
    )]
    pub resume: bool,

    #[arg(
        long,
        conflicts_with = "resume",
        help = "Ignore `.rpdl.state` and restart"
    )]
    pub no_resume: bool,

    #[arg(short, long, help = "Force resume if state is corrupted")]
    pub force: bool,

    #[command(flatten)]
    pub common: CommonDownloadArgs,

    #[command(flatten)]
    pub chunked: ChunkedOptions,

    #[command(flatten)]
    pub batch: BatchOptions,

    #[command(flatten)]
    pub github: GithubOptions,
}

#[derive(Args, Debug, Clone)]
#[command(next_help_heading = "Chunked Options")]
pub struct ChunkedOptions {
    #[arg(
        short = 'c',
        long,
        default_value = "8",
        value_name = "N",
        help = "Max concurrent chunks"
    )]
    pub max_chunks: usize,

    #[arg(
        short = 's',
        long,
        default_value = "5",
        value_name = "MB",
        value_parser = parse_size_mb,
        help = "Chunk size in MB"
    )]
    pub chunk_size: u64,

    #[arg(
        long,
        default_value = "smart",
        value_name = "MODE",
        help = "Chunking strategy"
    )]
    pub strategy: StrategyArg,

    #[arg(long, help = "Disable adaptive chunk sizing")]
    pub no_adaptive: bool,
}

#[derive(Args, Debug, Clone)]
#[command(next_help_heading = "Batch & Multi Options")]
pub struct BatchOptions {
    #[arg(
        short = 'j',
        long,
        default_value = "10",
        value_name = "N",
        help = "Max concurrent downloads"
    )]
    pub max_concurrent: usize,

    #[arg(long, help = "Download in unordered mode")]
    pub unordered: bool,

    #[arg(short, long, value_name = "STR", help = "Custom User-Agent")]
    pub user_agent: Option<String>,
}

#[derive(Args, Debug, Clone)]
#[command(next_help_heading = "GitHub Options")]
pub struct GithubOptions {
    #[arg(
        long,
        env = "GITHUB_TOKEN",
        value_name = "TOKEN",
        hide_env_values = true,
        help = "GitHub API token"
    )]
    pub token: Option<String>,

    #[arg(long, help = "Show release/repo info")]
    pub show_info: bool,
}

fn complete_targets(current: &OsStr) -> Vec<CompletionCandidate> {
    let is_resume = std::env::args_os().any(|arg| arg == "--resume");
    let state_candidates = find_state_candidates(current);

    if is_resume {
        return state_candidates;
    }

    let mut candidates = state_candidates;
    candidates.extend(PathCompleter::any().complete(current));
    candidates
}

fn find_state_candidates(current: &OsStr) -> Vec<CompletionCandidate> {
    let current_str = current.to_string_lossy();
    let (dir, file_prefix) = match current_str.rsplit_once('/') {
        Some((d, f)) => (Path::new(if d.is_empty() { "/" } else { d }), f),
        None => (Path::new("."), current_str.as_ref()),
    };

    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let target_file = name.strip_prefix('.')?.strip_suffix(STATE_SUFFIX)?;
            if !target_file.starts_with(file_prefix) {
                return None;
            }

            let display_path = if dir == Path::new(".") {
                target_file.to_string()
            } else {
                format!("{}/{}", dir.display(), target_file)
            };

            let help_text = std::fs::read_to_string(entry.path())
                .ok()
                .and_then(|json| serde_json::from_str::<DownloadState>(&json).ok())
                .map(|st| format!("Resumable ({:.1}% complete)", st.progress()))
                .unwrap_or_else(|| "Resumable download".to_string());

            Some(CompletionCandidate::new(display_path).help(Some(help_text.into())))
        })
        .collect()
}

pub async fn handle(args: GetArgs, ctx: &CliContext) -> Result<()> {
    if args.targets.is_empty() {
        return Err(DownloadError::InvalidUrl(
            "Provide at least one URL, batch file, or `gh:owner/repo` target".into(),
        ));
    }

    if args.resume {
        let file = PathBuf::from(&args.targets[0]);
        return handle_resume(file, args.force, ctx).await;
    }

    if let Some(repo) = args.targets[0].strip_prefix("gh:") {
        let tag = args.targets.get(1).map(String::as_str);
        let asset = args.targets.get(2).map(String::as_str);
        return handle_github(repo, tag, asset, &args, ctx).await;
    }

    if args.targets.len() == 1 {
        let target = &args.targets[0];
        let candidate_path = Path::new(target);

        if !target.contains("://") && candidate_path.is_file() {
            if !args.no_resume && DownloadState::state_file_path(candidate_path).is_file() {
                return handle_resume(candidate_path.to_path_buf(), args.force, ctx).await;
            }

            let content = tokio::fs::read_to_string(candidate_path).await?;
            let urls: Vec<String> = content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(ToString::to_string)
                .collect();

            if urls.is_empty() {
                eprintln!("{}", "No URLs found in batch file".red());
                return Ok(());
            }

            ctx.debug(format!(
                "Loaded {} URLs from {}",
                urls.len(),
                candidate_path.display()
            ));
            return handle_multi(urls, &args, ctx).await;
        }

        return handle_single(target, &args, ctx).await;
    }

    handle_multi(args.targets.clone(), &args, ctx).await
}

async fn handle_single(url: &str, args: &GetArgs, ctx: &CliContext) -> Result<()> {
    let output_path = resolve_single_output(url, args.output.as_deref());
    let state_path = DownloadState::state_file_path(&output_path);

    if !args.no_resume && state_path.is_file() {
        ctx.debug(format!(
            "Found existing state file {}, resuming...",
            state_path.display()
        ));
        return handle_resume(output_path, args.force, ctx).await;
    }

    if let Some(parent) = output_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent).await?;
    }

    let adaptive = !args.chunked.no_adaptive;
    let show_progress = ctx.show_progress(args.common.no_progress);

    ctx.debug(format!(
        "{}\n  URL: {}\n  Output: {}\n  Strategy: {:?} ({} chunks x {} MB)",
        "Starting download...".cyan(),
        url,
        output_path.display(),
        args.chunked.strategy,
        args.chunked.max_chunks,
        args.chunked.chunk_size / 1024 / 1024
    ));

    let config = ChunkedDownloadConfig::new()
        .chunk_size(args.chunked.chunk_size)
        .max_concurrent_chunks(args.chunked.max_chunks)
        .strategy(args.chunked.strategy.into())
        .adaptive_chunk_sizing(adaptive)
        .timeout(args.common.timeout)
        .progress_config(ProgressConfig::new().with_enabled(show_progress));

    let downloader = ChunkedDownload::new(config)?;

    let start = Instant::now();
    downloader.download(url, path_to_str(&output_path)?).await?;
    let elapsed = start.elapsed();

    ctx.info(format!(
        "\n{}\n  File: {}\n  Time: {:?}",
        "Download completed!".green().bold(),
        output_path.display(),
        elapsed
    ));

    if ctx.verbose && !ctx.quiet {
        let metrics = downloader.get_network_metrics().await;
        print_network_metrics(&metrics);
    }

    Ok(())
}

async fn handle_multi(urls: Vec<String>, args: &GetArgs, ctx: &CliContext) -> Result<()> {
    let output_dir = args.output.clone().unwrap_or_else(|| PathBuf::from("."));
    tokio::fs::create_dir_all(&output_dir).await?;

    let show_progress = ctx.show_progress(args.common.no_progress);

    ctx.debug(format!(
        "{}\n  Files: {}\n  Max concurrent: {}\n  Mode: {}",
        "Starting multi-file download...".cyan(),
        urls.len(),
        args.batch.max_concurrent,
        if args.batch.unordered {
            "unordered"
        } else {
            "ordered"
        }
    ));

    let mut builder = Downloader::builder()
        .with_timeout(args.common.timeout)
        .with_progress_config(ProgressConfig::new().with_enabled(show_progress));

    if let Some(ref ua) = args.batch.user_agent {
        builder = builder.with_user_agent(Some(ua.clone()));
    }

    let downloader = builder.build()?;

    let tasks: Vec<DownloadTask> = urls
        .into_iter()
        .enumerate()
        .map(|(idx, url)| {
            let filename = filename_from_url(&url, idx);
            DownloadTask::new(url).with_id(filename)
        })
        .collect();

    let start = Instant::now();
    let results = if args.batch.unordered {
        downloader.download_unordered(tasks).await
    } else {
        downloader.download(tasks).await
    };
    let elapsed = start.elapsed();

    let mut successful = 0usize;
    let mut failed = 0usize;

    for (idx, result) in results.into_iter().enumerate() {
        match result {
            Ok(download) => {
                let filename = download.id.unwrap_or_else(|| format!("file_{idx}"));
                let output_path = output_dir.join(&filename);
                tokio::fs::write(&output_path, &download.data).await?;
                successful += 1;

                ctx.debug(format!(
                    "  {} {} ({} bytes)",
                    "✓".green(),
                    filename,
                    download.data.len()
                ));
            }
            Err(e) => {
                failed += 1;
                eprintln!("  {} Download {} failed: {}", "✗".red(), idx, e);
            }
        }
    }

    ctx.info(format!(
        "\n{}\n  Successful: {}\n  Time: {:?}",
        "Downloads completed!".green().bold(),
        successful.to_string().green(),
        elapsed
    ));
    if failed > 0 {
        eprintln!("  Failed: {}", failed.to_string().red());
    }

    Ok(())
}

async fn handle_github(
    repo: &str,
    tag: Option<&str>,
    asset: Option<&str>,
    args: &GetArgs,
    ctx: &CliContext,
) -> Result<()> {
    ctx.debug(format!("Fetching GitHub release for {repo}..."));

    let mut manager = SpecializedDownloaderManager::new();
    if let Some(ref token) = args.github.token {
        manager = manager.with_github_token(token.clone());
    }

    let info = manager.download_github(repo, tag, asset).await?;

    if (args.github.show_info || ctx.verbose) && !ctx.quiet {
        println!("\n{}", "Release Information:".yellow());
        if let Some(ref desc) = info.description {
            println!("  {desc}");
        }
        if let Some(ref filename) = info.filename {
            println!("  Filename: {filename}");
        }
        println!("  Download URL: {}\n", info.url);
    }

    let fallback_name = info
        .filename
        .clone()
        .unwrap_or_else(|| filename_from_url(&info.url, 0));

    let output_path = match &args.output {
        Some(p) if p.is_dir() => p.join(fallback_name),
        Some(p) => p.clone(),
        None => PathBuf::from(fallback_name),
    };

    let config = ChunkedDownloadConfig::new()
        .timeout(args.common.timeout)
        .progress_config(
            ProgressConfig::new().with_enabled(ctx.show_progress(args.common.no_progress)),
        );

    let downloader = ChunkedDownload::new(config)?;
    let start = Instant::now();
    downloader
        .download(&info.url, path_to_str(&output_path)?)
        .await?;

    ctx.info(format!(
        "\n{}\n  File: {}\n  Time: {:?}",
        "Download completed!".green().bold(),
        output_path.display(),
        start.elapsed()
    ));

    Ok(())
}

async fn handle_resume(file: PathBuf, force: bool, ctx: &CliContext) -> Result<()> {
    let mut state = match DownloadState::load(&file).await? {
        Some(state) => state,
        None => {
            eprintln!(
                "{}\n  Looking for: {}",
                "No resume state found for this file".red(),
                DownloadState::state_file_path(&file).display()
            );
            return Ok(());
        }
    };

    if !force && !state.validate_integrity() {
        eprintln!(
            "{}\n  Use --force to attempt resume anyway",
            "Resume state appears corrupted!".red()
        );
        return Ok(());
    }

    if state.is_complete() {
        ctx.info("Download is already complete!".green());
        DownloadState::delete(&file).await?;
        return Ok(());
    }

    let progress = state.progress();
    let remaining = state.get_incomplete_chunks().len();

    ctx.info(format!(
        "{} Resuming download ({:.1}% complete, {} chunks remaining)...",
        "⟳".cyan(),
        progress,
        remaining
    ));

    let config = ChunkedDownloadConfig::new()
        .chunk_size(state.chunk_size)
        .progress_config(ProgressConfig::new().with_enabled(!ctx.quiet));

    let downloader = ChunkedDownload::new(config)?;
    let output_path = state.output_path.clone();
    let start = Instant::now();

    match downloader
        .resume(&mut state, path_to_str(&output_path)?)
        .await
    {
        Ok(_) => {
            ctx.info(format!(
                "\n{}\n  File: {}\n  Time: {:?}",
                "Resume completed successfully!".green().bold(),
                output_path.display(),
                start.elapsed()
            ));
            DownloadState::delete(&file).await?;
        }
        Err(e) => {
            eprintln!("\n{} {}", "Resume failed:".red(), e);
            eprintln!(
                "{}",
                "State file preserved for future resume attempts".yellow()
            );
        }
    }

    Ok(())
}

fn resolve_single_output(url: &str, output: Option<&Path>) -> PathBuf {
    let default_name = filename_from_url(url, 0);
    match output {
        Some(p) if p.is_dir() => p.join(default_name),
        Some(p) => p.to_path_buf(),
        None => PathBuf::from(default_name),
    }
}
