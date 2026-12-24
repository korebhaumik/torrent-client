# Torrent Desktop

A standalone macOS and Windows torrent client built with Rust, egui, and librqbit. No browser or Node.js runtime required.

## Features

- Add magnet links, infohashes, or `.torrent` files, including drag and drop.
- Download, seed, pause, resume, and manage files with session recovery.
- Search Pirate Bay, YTS, TV shows, and FitGirl.
- View transfer statistics, filter your library, and switch between dark and light themes.

## Watch while downloading

Choose **Stream** on a video search result or in its details. This adds the
torrent to your library or reuses an existing download. A single video starts
automatically. For a season or a pack, choose **Play** beside the episode you
want. You can also open torrent details and choose **Stream** beside a video
under Files. Resume paused downloads first.

On macOS, install IINA or VLC in Applications. Torrent Desktop prefers IINA
when both are present. On Windows, install VLC in its standard Program Files
location. Keep Torrent Desktop open while watching.

The player receives a temporary, file-specific localhost URL. Torrent Desktop
starts with a speed-dependent target of 4–64 MiB of contiguous verified video,
limited to the file size. During playback it adjusts read-ahead every second,
aiming for roughly 60–120 seconds (32–256 MiB) ahead of the player's requests.
A speed drop increases the target quickly. Sustained recovery reduces it gradually.
The reserve uses downloaded pieces on disk.

Before playback the app estimates demand from file size assuming an hour of video.
It then uses the player's recent read rate, which may differ from the actual
bitrate. Seeking starts a new read window. Slow or missing peers can still cause
stalls. The entire torrent continues downloading, including other episodes,
even after you close the player or cancel startup. Starting another stream,
pausing or removing the torrent, or quitting Torrent Desktop ends the stream.
An unused URL expires after 15 minutes without connections.

## Build and run

### macOS (Apple Silicon)

Requires macOS and Rust. The build script also uses Apple's Swift tools to generate icons when needed.

```sh
./scripts/build-macos.sh release
open dist/Torrent.app
```

The current build targets Apple Silicon. The app is locally signed, but not notarized.

### Windows (x64)

Build on Windows with Rust's `x86_64-pc-windows-msvc` toolchain and Visual Studio
Build Tools with **Desktop development with C++** (including the Windows SDK),
and [NASM](https://www.nasm.us/) on `PATH` for the TLS dependency's assembly code.
From the repository root in PowerShell (check `nasm -v` before building):

```powershell
rustup target add x86_64-pc-windows-msvc
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1 release
```

This produces `dist/Torrent-2.1.0-windows-x64.zip` and its `.zip.sha256` checksum.
Extract the ZIP and run `Torrent.exe` on Windows 10/11 x64. The executable embeds
its icon and version information and links the C runtime statically. No installer
or separate Visual C++ runtime is required. The Windows build is currently unsigned.

The [desktop workflow](.github/workflows/build.yml) tests and packages Windows x64
and macOS Apple Silicon on pushes to `main`/`codex/**`, pull requests, or a manual
run. Download the ZIPs and checksums from the workflow's artifacts. This workflow
does not publish releases. See [Windows release checks](docs/windows.md) before
distributing a build.

## Shortcuts

**⌘K** Add torrent · **⌘O** Choose file · **⌘F** Search · **⌘,** Preferences · **⌘Return** Submit · **Esc** Close

On Windows, use **Ctrl** in place of **⌘**. Shortcut labels adapt automatically.

## Storage

Downloads default to `~/Downloads/Torrent`; change the folder in Preferences.
Settings and session data live in `~/Library/Application Support/Torrent-Desktop/`.
On Windows they live in `%LOCALAPPDATA%\Torrent Desktop\data\`.
Preferences also supports importing a legacy WebTorrent `.state.json` session.

## Development

```sh
./scripts/cargo.sh run
./scripts/cargo.sh test -- --test-threads=1
```

On Windows use `cargo run` and `cargo test --locked -- --test-threads=1` directly.
Set `TORRENT_DATA_DIR` to an isolated folder when testing the UI on either platform.

See [AGENTS.md](AGENTS.md) for architecture and contribution guidelines,
[search verification](postman/simulations/discovery.context.md) for HTTP checks,
and the [optimization report](docs/optimization.md) for measurements and regression coverage.
