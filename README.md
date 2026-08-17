# yt-tui

`yt-tui` is a fast, terminal-based user interface (TUI) for downloading YouTube videos, built in Rust. It wraps `yt-dlp` and `ffmpeg` to provide a robust, crash-free, and interactive download experience directly from your terminal.

## Features

- **Input View**: Seamlessly paste and load YouTube URLs.
- **Options View**: Automatically fetches video metadata and displays available formats and qualities.
- **Queue View**: Manage your active and pending downloads with a real-time progress gauge and ETA.
- **Background Agent**: Downloads are processed asynchronously, meaning the UI never freezes or blocks.
- **Custom Configuration**: Reads from `~/.local/share/yt-tui/config.toml` (or your OS's local data directory) to specify default download paths, preferred qualities, and audio formats.
- **Crash Resilience**: Built-in panic hooks ensure your terminal is restored to a usable state even if an unexpected error occurs.
- **Logging**: Hidden background logs are written to `debug.log` using `tracing-appender`, keeping your terminal clean.

## Prerequisites

Before running `yt-tui`, you must have the following installed and accessible in your system's `$PATH`:

- [yt-dlp](https://github.com/yt-dlp/yt-dlp)
- [ffmpeg](https://ffmpeg.org/)
- A JavaScript runtime: [Node.js](https://nodejs.org/), [Deno](https://deno.land/), [Bun](https://bun.sh/), or [QuickJS](https://bellard.org/quickjs/) (required by modern `yt-dlp` to solve YouTube JS challenges and avoid 429 errors; `yt-tui` auto-detects installed runtimes).

The application will check for these dependencies on startup and exit gracefully if core dependencies are not found.

## Installation

### Building from Source

Ensure you have Rust and Cargo installed, then run:

```bash
cargo build --release
```

Move the compiled binary to a directory in your `$PATH`, for example:

```bash
cp target/release/yt-tui ~/.local/bin/yt-tui
```

### Configuration (Optional)

You can customize `yt-tui` by creating a `config.toml` file in your system's config directory (e.g., `~/.config/yt-tui/config.toml` on Linux).

Example `config.toml`:

```toml
default_download_path = "/home/user/Downloads"
preferred_video_quality = "1080p"
default_audio_format = "mp3"
embed_thumbnail = true

# Optional: Override JS runtime (auto-detected by default from node/deno/bun/quickjs)
# js_runtime = "node"

# Optional: Custom fallback player clients for YouTube extraction
# player_clients = "ios,android,web,tv,web_safari"

# Optional: Browser cookies for bypassing rate limits / bot detection
# cookies_from_browser = "firefox"
# cookies_file = "/path/to/cookies.txt"

# Optional: Custom additional arguments passed to yt-dlp
# extra_args = ["--geo-bypass"]
```

## Usage

Start the application by running:

```bash
yt-tui
```

### Keybindings

- `Tab` / `Shift+Tab`: Cycle through the different tabs (Input, Options, Queue, Log).
- `Enter`: 
  - **Input Tab**: Fetches metadata for the pasted URL and moves to the Options tab.
  - **Options Tab**: Adds the video to the download queue and moves to the Queue tab.
- `q`: Quit the application.

## Architecture & State

The app is built using the `ratatui` crate for the terminal interface and `tokio` for the async runtime. The core state relies on an unbounded MPSC channel where background workers (like the metadata fetcher or the download executor) communicate with the main rendering loop using defined `AppEvent` enums.
