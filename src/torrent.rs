use {
    crate::error::{DownloadError, Result},
    colored::Colorize,
    mtorrent::{
        app::{dht, main},
        utils::listener::{StateListener, StateSnapshot},
    },
    mtorrent_base::input::{MagnetLink, Metainfo},
    mtorrent_dht::CommandSink,
    mtorrent_utils::peer_id::PeerId,
    regex::Regex,
    std::{
        future::Future,
        io::Write,
        path::{Path, PathBuf},
        sync::{Arc, OnceLock},
        time::Duration,
    },
    tokio::{runtime, sync::Notify, task},
};

pub struct TorrentDownloader {
    default_download_dir: PathBuf,
    config_dir: PathBuf,
    _dht_handle: dht::Handle,
    dht_cmd: CommandSink,
}

impl TorrentDownloader {
    pub async fn new(download_dir: PathBuf) -> Result<Self> {
        if !download_dir.exists() {
            tokio::fs::create_dir_all(&download_dir)
                .await
                .map_err(|e| {
                    DownloadError::InvalidUrl(format!("Failed to create download directory: {}", e))
                })?;
        }

        let config_dir = crate::cli::utils::app_config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("rpdl")
            .join("mtorrent");

        tokio::fs::create_dir_all(&config_dir).await.map_err(|e| {
            DownloadError::InvalidUrl(format!("Failed to create mtorrent config dir: {}", e))
        })?;

        let (dht_handle, dht_cmd) = dht::launch_dht_node_runtime(dht::Config {
            local_port: 0,
            bind_interface: None,
            max_concurrent_queries: None,
            config_dir: config_dir.clone(),
            use_upnp: true,
            bootstrap_nodes_override: None,
            query_timeout: None,
        })
        .map_err(|e| DownloadError::InvalidUrl(format!("Failed to start DHT node: {}", e)))?;

        Ok(Self {
            default_download_dir: download_dir,
            config_dir,
            _dht_handle: dht_handle,
            dht_cmd,
        })
    }

    pub async fn download_from_url(
        &self,
        url: &str,
        output_dir: Option<PathBuf>,
        list_only: bool,
        file_pattern: Option<String>,
        show_progress: bool,
    ) -> Result<()> {
        if url.is_empty() {
            return Err(DownloadError::InvalidUrl("URL cannot be empty".into()));
        }

        println!("{}", "Parsing torrent/magnet link...".cyan());

        let target_dir = output_dir.unwrap_or_else(|| self.default_download_dir.clone());
        if !target_dir.exists() {
            tokio::fs::create_dir_all(&target_dir).await.map_err(|e| {
                DownloadError::InvalidUrl(format!("Failed to create output directory: {}", e))
            })?;
        }

        let resolved = self.resolve_source(url).await?;

        if list_only {
            let info = self.get_info(url).await?;
            println!("\n{}", "Torrent files:".cyan().bold());

            if info.files.is_empty() {
                println!("  {}", "No files found in torrent".yellow());
            } else {
                for (idx, file) in info.files.iter().enumerate() {
                    println!("  [{}] {} ({})", idx, file.name, humanize_bytes(file.size));
                }
            }

            println!(
                "\n{} {}",
                "Total size:".yellow(),
                humanize_bytes(info.total_size)
            );
            return Ok(());
        }

        let file_selection = if let Some(pattern) = file_pattern {
            let re = Regex::new(&pattern)
                .map_err(|e| DownloadError::InvalidUrl(format!("Invalid file regex: {}", e)))?;

            let info = self.get_info(url).await?;
            let indices: Vec<usize> = info
                .files
                .iter()
                .enumerate()
                .filter(|(_, f)| re.is_match(&f.name))
                .map(|(idx, _)| idx)
                .collect();

            if indices.is_empty() {
                return Err(DownloadError::InvalidUrl(
                    "No files matched the provided file pattern".into(),
                ));
            }

            main::FileSelection::Only(indices)
        } else {
            main::FileSelection::All
        };

        let metainfo_uri = match &resolved {
            ResolvedSource::Magnet(m) => m.clone(),
            ResolvedSource::TorrentFile { path, .. } => path.to_string_lossy().into_owned(),
        };

        println!("{}", "Starting download...".green().bold());

        let cfg = main::Config {
            local_peer_id: generate_peer_id(),
            output_dir: target_dir,
            config_dir: self.config_dir.clone(),
            use_upnp: true,
            pwp_port: None,
            bind_interface: None,
            download_strategy: main::DownloadStrategy::RarestFirst,
            mode: main::Mode::Leech,
            file_selection,
        };

        let listener = ConsoleProgressListener { show_progress };

        run_single_torrent_on_local_thread(
            metainfo_uri,
            listener,
            std::future::pending(),
            cfg,
            self.dht_cmd.clone(),
        )
        .await?;

        println!("\n{}", "Torrent download completed!".green().bold());
        Ok(())
    }

    pub async fn get_info(&self, url: &str) -> Result<TorrentInfo> {
        if url.is_empty() {
            return Err(DownloadError::InvalidUrl("URL cannot be empty".into()));
        }

        let resolved = self.resolve_source(url).await?;

        match resolved {
            ResolvedSource::TorrentFile { path, .. } => parse_metainfo_file(&path),
            ResolvedSource::Magnet(magnet_uri) => {
                let magnet: MagnetLink = magnet_uri.parse().map_err(|e| {
                    DownloadError::InvalidUrl(format!("Invalid magnet link: {}", e))
                })?;

                let temp_dir = std::env::temp_dir().join(format!("rpdl_meta_{}", unique_suffix()));
                tokio::fs::create_dir_all(&temp_dir).await.map_err(|e| {
                    DownloadError::InvalidUrl(format!("Failed to create temp dir: {}", e))
                })?;

                let expected_torrent_path =
                    temp_dir.join(format!("{}.torrent", magnet.name().unwrap_or("unnamed")));

                let cancel_notify = Arc::new(Notify::new());
                let listener = MetadataOnlyListener {
                    cancel_notify: cancel_notify.clone(),
                    triggered: false,
                };

                let cfg = main::Config {
                    local_peer_id: generate_peer_id(),
                    output_dir: temp_dir.clone(),
                    config_dir: self.config_dir.clone(),
                    use_upnp: true,
                    pwp_port: None,
                    bind_interface: None,
                    download_strategy: main::DownloadStrategy::RarestFirst,
                    mode: main::Mode::Leech,
                    file_selection: main::FileSelection::All,
                };

                let cancel_fut = {
                    let cancel_notify = cancel_notify.clone();
                    async move {
                        cancel_notify.notified().await;
                    }
                };

                let _ = run_single_torrent_on_local_thread(
                    magnet_uri,
                    listener,
                    cancel_fut,
                    cfg,
                    self.dht_cmd.clone(),
                )
                .await;

                let info = parse_metainfo_file(&expected_torrent_path);
                let _ = tokio::fs::remove_dir_all(&temp_dir).await;
                info
            }
        }
    }

    async fn resolve_source(&self, url: &str) -> Result<ResolvedSource> {
        if url.starts_with("magnet:") {
            let _: MagnetLink = url
                .parse()
                .map_err(|e| DownloadError::InvalidUrl(format!("Invalid magnet link: {}", e)))?;
            Ok(ResolvedSource::Magnet(url.to_string()))
        } else if url.starts_with("http://") || url.starts_with("https://") {
            let bytes = reqwest::get(url)
                .await
                .map_err(|e| {
                    DownloadError::InvalidUrl(format!("Failed to fetch torrent URL: {}", e))
                })?
                .bytes()
                .await
                .map_err(|e| {
                    DownloadError::InvalidUrl(format!("Failed to read torrent bytes: {}", e))
                })?;

            if bytes.is_empty() {
                return Err(DownloadError::InvalidUrl(
                    "Downloaded torrent file is empty".into(),
                ));
            }

            let temp_dir = std::env::temp_dir().join(format!("rpdl_dl_{}", unique_suffix()));
            tokio::fs::create_dir_all(&temp_dir).await.map_err(|e| {
                DownloadError::InvalidUrl(format!("Failed to create temp dir: {}", e))
            })?;
            let temp_path = temp_dir.join("downloaded.torrent");
            tokio::fs::write(&temp_path, &bytes).await.map_err(|e| {
                DownloadError::InvalidUrl(format!("Failed to write temp .torrent file: {}", e))
            })?;

            Ok(ResolvedSource::TorrentFile {
                path: temp_path,
                _cleanup_dir: Some(TempDirGuard(temp_dir)),
            })
        } else {
            let path = PathBuf::from(url);
            if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
                return Err(DownloadError::InvalidUrl(format!(
                    "Torrent file not found: {}",
                    url
                )));
            }
            Ok(ResolvedSource::TorrentFile {
                path,
                _cleanup_dir: None,
            })
        }
    }
}

enum ResolvedSource {
    Magnet(String),
    TorrentFile {
        path: PathBuf,
        _cleanup_dir: Option<TempDirGuard>,
    },
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn run_single_torrent_on_local_thread<L, C>(
    metainfo_uri: String,
    listener: L,
    cancel: C,
    cfg: main::Config,
    dht_cmd: CommandSink,
) -> Result<main::Outcome>
where
    L: StateListener + Send + 'static,
    C: Future<Output = ()> + Send + 'static,
{
    let outer_rt = runtime::Handle::current();

    tokio::task::spawn_blocking(move || {
        let local_rt = runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| {
                DownloadError::InvalidUrl(format!("Failed to build local runtime: {}", e))
            })?;

        let local_set = task::LocalSet::new();
        let ctx = main::Context {
            dht_handle: Some(dht_cmd),
            pwp_runtime: outer_rt.clone(),
            storage_runtime: outer_rt,
        };

        local_set
            .block_on(
                &local_rt,
                main::single_torrent(metainfo_uri, listener, cancel, cfg, ctx),
            )
            .map_err(|e| DownloadError::InvalidUrl(format!("Torrent engine error: {}", e)))
    })
    .await
    .map_err(|e| DownloadError::InvalidUrl(format!("Torrent worker panicked: {}", e)))?
}

struct ConsoleProgressListener {
    show_progress: bool,
}

impl StateListener for ConsoleProgressListener {
    const INTERVAL: Duration = Duration::from_secs(1);

    fn on_snapshot(&mut self, snapshot: StateSnapshot<'_>) {
        if !self.show_progress {
            return;
        }

        if snapshot.bytes.total == 0 && snapshot.metainfo.total_pieces > 0 {
            print!(
                "\r{} Fetching metadata: {} / {} pieces   ",
                "↓".cyan(),
                snapshot.metainfo.downloaded_pieces,
                snapshot.metainfo.total_pieces
            );
            let _ = std::io::stdout().flush();
            return;
        }

        if snapshot.bytes.total > 0 {
            let downloaded = snapshot.bytes.downloaded as u64;
            let total = snapshot.bytes.total as u64;

            if downloaded >= total {
                println!("\r{} 100% - Download complete!             ", "✓".green());
            } else {
                let pct = (downloaded as f64 / total as f64 * 100.0) as u64;
                print!(
                    "\r{} {}% - Downloaded: {} / {} (peers: {})   ",
                    "↓".cyan(),
                    pct,
                    humanize_bytes(downloaded),
                    humanize_bytes(total),
                    snapshot.peers.len()
                );
                let _ = std::io::stdout().flush();
            }
        }
    }
}

struct MetadataOnlyListener {
    cancel_notify: Arc<Notify>,
    triggered: bool,
}

impl StateListener for MetadataOnlyListener {
    const INTERVAL: Duration = Duration::from_millis(250);

    fn on_snapshot(&mut self, snapshot: StateSnapshot<'_>) {
        if !self.triggered
            && snapshot.metainfo.total_pieces > 0
            && snapshot.metainfo.downloaded_pieces >= snapshot.metainfo.total_pieces
        {
            self.triggered = true;
            self.cancel_notify.notify_one();
        }
    }
}

fn parse_metainfo_file(path: &Path) -> Result<TorrentInfo> {
    let metainfo = Metainfo::from_file(path)
        .map_err(|e| DownloadError::InvalidUrl(format!("Failed to parse .torrent file: {}", e)))?;

    let name = metainfo.name().unwrap_or("").to_string();

    let mut files = Vec::new();
    let mut total_size = 0u64;

    if let Some(file_iter) = metainfo.files() {
        for (len, file_path) in file_iter {
            let size = len as u64;
            total_size += size;
            files.push(FileInfo {
                name: file_path.to_string_lossy().into_owned(),
                size,
            });
        }
    } else if let Some(len) = metainfo.length() {
        let size = len as u64;
        total_size = size;
        files.push(FileInfo {
            name: name.clone(),
            size,
        });
    }

    Ok(TorrentInfo {
        name,
        total_size,
        files,
    })
}

fn generate_peer_id() -> PeerId {
    static PEER_ID: OnceLock<PeerId> = OnceLock::new();
    *PEER_ID.get_or_init(|| {
        let mut bytes = *b"-RP0001-000000000000";
        let nanos = unique_suffix().to_le_bytes();
        bytes[8..16].copy_from_slice(&nanos);
        PeerId::from(bytes)
    })
}

fn unique_suffix() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

#[derive(Debug, Clone)]
pub struct TorrentInfo {
    pub name: String,
    pub total_size: u64,
    pub files: Vec<FileInfo>,
}

#[derive(Debug, Clone)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
}

fn humanize_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;

    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }

    format!("{:.2} {}", size, UNITS[unit_idx])
}
