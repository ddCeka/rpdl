use {
    crate::{
        error::{DownloadError, Result},
        network_monitor::NetworkMetrics,
    },
    colored::*,
    std::path::{Path, PathBuf},
};

pub fn path_to_str(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| DownloadError::InvalidUrl(format!("Non-UTF-8 path: {}", path.display())))
}

pub fn filename_from_url(url: &str, fallback_idx: usize) -> String {
    let raw = url
        .split('?')
        .next()
        .and_then(|base| base.split('/').next_back())
        .filter(|s| !s.is_empty())
        .map(sanitize_filename)
        .unwrap_or_default();

    if raw.is_empty() {
        format!("file_{fallback_idx}")
    } else {
        raw
    }
}

pub fn humanize_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;

    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }

    format!("{:.2} {}", size, UNITS[unit_idx])
}

pub fn sanitize_filename(filename: &str) -> String {
    filename
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_ascii_alphanumeric() || c.is_whitespace() || ".-_()[]{}".contains(c) => c,
            _ => '_',
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn app_config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rpdl")
}

pub fn print_network_metrics(metrics: &NetworkMetrics) {
    println!("\n{}", "Network Metrics:".yellow());
    println!(
        "  Bandwidth: {:.2} Mbps",
        metrics.bandwidth_bps / 1_000_000.0
    );
    println!(
        "  Throughput: {:.2} Mbps",
        metrics.throughput_bps / 1_000_000.0
    );
    println!("  Avg chunk time: {:.0} ms", metrics.avg_chunk_time_ms);
    println!("  Packet loss: {:.2}%", metrics.packet_loss_rate * 100.0);
    println!("  Jitter: {:.2} ms", metrics.jitter_ms);
}
