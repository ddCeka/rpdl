# rpdl

A fast, modular Rust command-line downloader supporting multi-threaded HTTP/HTTPS chunked transfers, resumable downloads, batch queues, GitHub releases, scheduled tasks, and BitTorrent/magnet links.

## Features

- **Multi-Threaded Chunked Downloads (`single`):** Splits large files into concurrent byte-range chunks with adaptive sizing and configurable download strategies (`simple` or `smart`).
- **Resumable Transfers (`resume`):** Persists download progress and chunk state so interrupted transfers can resume without re-downloading completed segments.
- **Concurrent Multi-URL & Batch Queues (`multi`, `batch`):** Downloads multiple URLs simultaneously or processes URL lists from a text file.
- **BitTorrent & Magnet Support (`torrent`, `torrent-info`):** Pure-Rust BitTorrent engine powered by `mtorrent` with DHT, selective file filtering via regex (`--select`), and metadata inspection (`--list-only`).
- **GitHub Release & Source Fetcher (`specialized github`):** Downloads release assets (by tag or `latest`), main branch archives, or specific commits directly via the GitHub API.
- **Scheduled Downloads (`schedule`):** Queues one-off or recurring downloads (`hourly`, `daily`, `weekly`, `monthly`) using RFC 3339 timestamps.
- **Network Diagnostics & Shell Completions (`info`, `completions`):** Probes server chunking support/throughput and generates completions for `bash`, `elvish`, `fish`, and `zsh`.

## Installation

Build from source using Cargo (Rust 2024 edition):

```bash
git clone https://github.com/ddCeka/rpdl.git
cd rpdl
cargo build --release
```

The compiled binary will be located at `target/release/rpdl`.

## Quick Start

```bash
# Multi-chunk download of a single file
rpdl single https://example.com/archive.tar.gz -o archive.tar.gz

# Resume an interrupted download
rpdl resume archive.tar.gz

# Download multiple files concurrently into a directory
rpdl multi -o ./downloads https://example.com/file1.zip https://example.com/file2.zip

# Download URLs listed in a file (one URL per line)
rpdl batch urls.txt -o ./downloads -c 8

# Download a specific GitHub release asset
rpdl specialized github rust-lang/rust 1.85.0 rustc -o ./downloads

# Download a magnet link or .torrent file (or filter specific files by regex)
rpdl torrent "magnet:?xt=urn:btih:..." -o ./downloads --select ".*\.mkv$"

# Inspect files inside a torrent without downloading
rpdl torrent-info path/to/file.torrent

# Schedule a recurring daily download
rpdl schedule add daily-backup https://example.com/backup.tar.gz -o ./backup.tar.gz --at "2026-12-11T02:00:00Z" --repeat daily
rpdl schedule start
```

---

## Command-Line Reference

**Usage:** `rpdl [OPTIONS] <COMMAND>`

### Global Options

| Flag | Description |
| :--- | :--- |
| `-v`, `--verbose` | Enable verbose output |
| `-q`, `--quiet` | Suppress all output except errors |
| `-h`, `--help` | Print help information |

### `rpdl single`

Download a single file with multi-threaded chunks.

**Usage:** `rpdl single [OPTIONS] --output <OUTPUT> <URL>`

* `<URL>`: URL to download
* `-o`, `--output <OUTPUT>`: Output file path
* `-c`, `--max-chunks <MAX_CHUNKS>`: Maximum concurrent chunks (default: `8`)
* `-s`, `--chunk-size <CHUNK_SIZE>`: Chunk size in MB (default: `5`)
* `--strategy <STRATEGY>`: Download strategy: `simple` or `smart` (default: `smart`)
* `--no-adaptive`: Disable adaptive chunk sizing
* `--no-progress`: Disable progress bars
* `-t`, `--timeout <TIMEOUT>`: Timeout in seconds (default: `30`)

### `rpdl multi`

Download multiple files concurrently.

**Usage:** `rpdl multi [OPTIONS] [URLS]...`

* `[URLS]...`: URLs to download (can be specified multiple times)
* `-o`, `--output-dir <OUTPUT_DIR>`: Output directory for downloaded files
* `-c`, `--max-concurrent <MAX_CONCURRENT>`: Maximum concurrent downloads (default: `10`)
* `--unordered`: Download files in unordered mode (faster)
* `--no-progress`: Disable progress bars
* `-t`, `--timeout <TIMEOUT>`: Timeout in seconds per file (default: `30`)
* `-u`, `--user-agent <USER_AGENT>`: Custom user agent string

### `rpdl batch`

Download URLs from a file (one per line).

**Usage:** `rpdl batch [OPTIONS] <FILE>`

* `<FILE>`: File containing URLs (one per line)
* `-o`, `--output-dir <OUTPUT_DIR>`: Output directory for downloaded files
* `-c`, `--max-concurrent <MAX_CONCURRENT>`: Maximum concurrent downloads (default: `10`)
* `--no-progress`: Disable progress bars
* `-t`, `--timeout <TIMEOUT>`: Timeout in seconds per file (default: `30`)

### `rpdl specialized`

Download from specialized sites using their APIs.

* `rpdl specialized list`: List all supported specialized sites
* `rpdl specialized github [OPTIONS] --output <OUTPUT> <REPO> [TAG] [ASSET]`
  * `<REPO>`: `owner/repo` or `owner/repo#commit`
  * `[TAG]`: Optional tag name or `latest` (defaults to `main` branch source archive if omitted)
  * `[ASSET]`: Optional asset filename substring filter
  * `-o`, `--output <OUTPUT>`: Output file or directory path
  * `--token <TOKEN>`: GitHub personal access token (optional)
  * `--show-info`: Show release/repository information

### `rpdl torrent` & `rpdl torrent-info`

Download or inspect torrents and magnet links.

* `rpdl torrent [OPTIONS] <SOURCE>`
  * `<SOURCE>`: `.torrent` file path, HTTP(S) `.torrent` URL, or `magnet:` URI
  * `-o`, `--output-dir <OUTPUT_DIR>`: Output directory
  * `--select <SELECT>`: Select specific files using a regex pattern
  * `--list-only`: List files and sizes without downloading
  * `--no-progress`: Disable progress display
* `rpdl torrent-info <SOURCE>`: Display torrent name, total size, and file list

### `rpdl schedule`

Manage and run scheduled downloads (persisted in `~/.config/rpdl/schedule.json`).

* `rpdl schedule add [OPTIONS] --output <OUTPUT> --at <AT> <ID> <URL>`
  * `<ID>`: Unique identifier for the scheduled job
  * `<URL>`: URL to download
  * `-o`, `--output <OUTPUT>`: Output file path
  * `--at <AT>`: Schedule time in RFC 3339 format (e.g., `2026-12-11T02:00:00Z`)
  * `--repeat <REPEAT>`: Optional repeat interval (`hourly`, `daily`, `weekly`, `monthly`)
* `rpdl schedule list`: List all scheduled downloads
* `rpdl schedule remove <ID>`: Remove a scheduled download
* `rpdl schedule toggle [--enable] <ID>`: Enable or disable a scheduled download
* `rpdl schedule start`: Start the background scheduler daemon

### `rpdl info`

Show network metrics and chunking capability for a URL.

**Usage:** `rpdl info [OPTIONS] <URL>`

* `<URL>`: URL to test
* `-s`, `--samples <SAMPLES>`: Number of test chunks to download (default: `5`)

### `rpdl resume`

Resume an interrupted download.

**Usage:** `rpdl resume [OPTIONS] <FILE>`

* `<FILE>`: Path to the incomplete download file
* `-f`, `--force`: Force resume even if state verification fails

### `rpdl completions`

Generate shell completion scripts.

**Usage:** `rpdl completions <SHELL>`

* `<SHELL>`: Target shell: `bash`, `elvish`, `fish`, or `zsh`

## License

[MIT](LICENSE)
