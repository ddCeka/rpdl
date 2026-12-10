# rpdl

A fast, modular Rust command-line downloader supporting multi-threaded HTTP/HTTPS chunked transfers, automatic resume, batch queues, GitHub releases, scheduled tasks, and BitTorrent/magnet links.

## Features

- **Unified Download Engine (`get` / bare URL):** Automatically detects single URLs, multiple concurrent URLs, local batch URL lists, `gh:owner/repo` targets, and `.rpdl.state` resume files from a single command.
- **Multi-Threaded Chunked Downloads:** Splits large files into concurrent byte-range chunks with adaptive sizing and configurable download strategies (`simple` or `smart`).
- **Automatic & Explicit Resume (`--resume`):** Persists chunk state in hidden `.{filename}.rpdl.state` sidecars and automatically resumes interrupted transfers unless `--no-resume` is passed.
- **BitTorrent & Magnet Support (`torrent`):** Pure-Rust BitTorrent engine powered by `mtorrent` with DHT, selective file filtering via regex (`--select`), and metadata inspection (`--info`, `--list-only`).
- **GitHub Release & Source Fetcher (`gh:owner/repo`):** Downloads release assets (by tag or `latest`), main branch archives, or specific commits directly via the GitHub API.
- **Scheduled Downloads (`schedule`):** Queues one-off or recurring downloads (`hourly`, `daily`, `weekly`, `monthly`) using RFC 3339 timestamps.
- **Network Diagnostics & Dynamic Shell Completions (`probe`, `completions`):** Benchmarks connection throughput/latency and supports both static and live runtime tab-completion for `bash`, `fish`, and `zsh`.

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
# Multi-chunk download of a single file (subcommand `get` is optional)
rpdl https://example.com/archive.tar.gz -o archive.tar.gz
rpdl get https://example.com/archive.tar.gz

# Resume an interrupted download (or re-run the same command to auto-resume)
rpdl get --resume archive.tar.gz

# Download multiple files concurrently into a directory
rpdl get -o ./downloads https://example.com/file1.zip https://example.com/file2.zip

# Download URLs listed in a batch file (one URL per line, `#` comments ignored)
rpdl get urls.txt -o ./downloads -j 8

# Download a specific GitHub release asset or source archive
rpdl get gh:rust-lang/rust 1.85.0 rustc -o ./downloads

# Download a magnet link or .torrent file (or filter specific files by regex)
rpdl torrent "magnet:?xt=urn:btih:..." -o ./downloads --select ".*\.mkv$"

# Inspect files inside a torrent without downloading
rpdl torrent path/to/file.torrent --info

# Schedule a recurring daily download
rpdl schedule add daily-backup https://example.com/backup.tar.gz -o ./backup.tar.gz --at "2026-12-11T02:00:00Z" --repeat daily
rpdl schedule start
```

---

## Command-Line Reference

**Usage:**
```text
rpdl [OPTIONS] [TARGETS]...
rpdl <COMMAND>
```

### Global Options

| Flag | Description |
| :--- | :--- |
| `-v`, `--verbose` | Enable verbose output |
| `-q`, `--quiet` | Suppress all non-error output |
| `-h`, `--help` | Print help information |
| `-V`, `--version` | Print version information |

### `rpdl get` (alias: `dl`, or omit subcommand)

Download files from URLs, local batch files, `gh:owner/repo` targets, or `.rpdl.state` resume files.

**Usage:** `rpdl [get] [OPTIONS] [TARGETS]...`

* `[TARGETS]...`: One or more URLs, a local batch file path, or `gh:owner/repo [TAG] [ASSET]`
* `-o`, `--output <PATH>`: Output file path (single download) or directory (multi/batch)
* `--resume`: Resume an interrupted download file
* `--no-resume`: Ignore existing `.{filename}.rpdl.state` and restart from scratch
* `-f`, `--force`: Force resume even if state verification fails
* `--no-progress`: Disable progress bars
* `-t`, `--timeout <SEC>`: Timeout in seconds (default: `30`)

#### Chunked Options (Single File)
* `-c`, `--max-chunks <N>`: Maximum concurrent chunks (default: `8`)
* `-s`, `--chunk-size <MB>`: Chunk size in MB (default: `5`)
* `--strategy <MODE>`: Chunking strategy: `simple` or `smart` (default: `smart`)
* `--no-adaptive`: Disable adaptive chunk sizing

#### Batch & Multi Options
* `-j`, `--max-concurrent <N>`: Maximum concurrent file downloads (default: `10`)
* `--unordered`: Download multiple files in unordered mode
* `-u`, `--user-agent <STR>`: Custom `User-Agent` header

#### GitHub Options (`gh:owner/repo`)
* `--token <TOKEN>`: GitHub personal access token (also reads `GITHUB_TOKEN`)
* `--show-info`: Print GitHub release/repository metadata before downloading

### `rpdl torrent` (alias: `t`)

Download or inspect torrents and magnet links.

**Usage:** `rpdl torrent [OPTIONS] <SOURCE>`

* `<SOURCE>`: `.torrent` file path, HTTP(S) `.torrent` URL, or `magnet:` URI
* `-o`, `--output <DIR>`: Output directory (default: `.`)
* `-i`, `--info`: Inspect torrent name, total size, and file count (pass `-v` to list all files)
* `--select <REGEX>`: Select specific files using a regex pattern
* `--list-only`: List files without downloading
* `--no-progress`: Disable progress display

### `rpdl schedule` (alias: `sched`)

Manage and run scheduled downloads (persisted in `~/.config/rpdl/schedule.json`).

* `rpdl schedule add [OPTIONS] --output <PATH> --at <RFC3339> <ID> <URL>`
  * `<ID>`: Unique identifier for the scheduled job
  * `<URL>`: URL to download
  * `-o`, `--output <PATH>`: Output file path
  * `--at <RFC3339>`: Schedule time in RFC 3339 format (e.g., `2026-12-11T02:00:00Z`)
  * `--repeat <INTERVAL>`: Optional repeat interval (`hourly`, `daily`, `weekly`, `monthly`)
* `rpdl schedule list` (alias: `l`): List all scheduled downloads
* `rpdl schedule remove <ID>` (alias: `rm`): Remove a scheduled download
* `rpdl schedule toggle [--enable] <ID>` (alias: `tog`): Enable or disable a scheduled download
* `rpdl schedule start`: Start the background scheduler daemon

### `rpdl probe` (alias: `bench`)

Benchmark connection speed and network metrics for a URL.

**Usage:** `rpdl probe [OPTIONS] <URL>`

* `<URL>`: URL to benchmark
* `-s`, `--samples <N>`: Number of test chunks to download (default: `5`)

### `rpdl completions` (alias: `comp`)

Generate static or dynamic shell completion scripts for `bash`, `fish`, or `zsh`.

**Usage:** `rpdl completions [OPTIONS] <SHELL>`

* `<SHELL>`: Target shell: `bash`, `fish`, or `zsh`
* `--dynamic`: Output shell hook for live runtime completions (autocompletes `.rpdl.state` files, local paths, and scheduled job IDs)

```bash
# Bash
source <(rpdl completions bash --dynamic)

# Fish
rpdl completions fish --dynamic | source

# Zsh
source <(rpdl completions zsh --dynamic)
```

---

## Development

### Auto-Generating the CLI Reference

To keep the Markdown CLI reference in sync after adding or changing flags, enable the optional `genreadme` feature and run the hidden `--genreadme` flag:

```bash
cargo run --features genreadme -- --genreadme > CLI_REFERENCE.md
```

*(Because `clap-markdown` is gated behind the `genreadme` feature, it is excluded from standard release builds.)*

## License

[MIT](LICENSE)
