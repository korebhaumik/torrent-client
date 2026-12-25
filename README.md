# Torrent Desktop

A standalone macOS and Windows torrent client built with Rust, egui, and librqbit. No browser or Node.js runtime required.
It is part of the Pirate Signal suite and shares its look.

## Features

- Add magnet links, infohashes, or `.torrent` files, including drag and drop.
- Download, seed, pause, resume, and manage files with session recovery.
- Search Pirate Bay, YTS, TV shows, and FitGirl. TV searches use EZTV, or Pirate Bay's
  TV categories when EZTV is unavailable.
- View transfer statistics, filter your library, and switch between dark and light themes.

## Watch while downloading

Choose **Stream** on a video search result or in its details. This adds the
torrent to your library or reuses an existing download. A single video starts
automatically. For a season or a pack, choose **Play** beside the episode you
want. You can also open torrent details and choose **Stream** beside a video
under Files. Resume paused downloads first.

Video plays inside Torrent Desktop. On macOS the app bundles its own decoders,
so no separate player or codec pack is needed:

- **Files:** MKV, WebM, MP4, MOV, AVI, WMV, TS, M2TS, and MPEG.
- **Video:** H.264, HEVC, AV1, VP9, VP8, MPEG-1/2/4 (including Xvid and DivX),
  WMV, VC-1, and Theora, with 10-bit color. HDR10 and HLG are converted to
  standard brightness. H.264, HEVC, and VP9 use the Mac's video hardware.
- **Audio:** AAC, AC-3, E-AC-3, DTS, TrueHD, FLAC, ALAC, Opus, Vorbis, MP3, WMA,
  and PCM, mixed to stereo.

The player uses the file's default audio track and does not show subtitles yet.
Dolby Vision files without an HDR10 layer play with wrong colors.

Windows uses Media Foundation, where MKV and other formats depend on the codecs
installed on the PC. If a file cannot be decoded, you can opt to open the same
stream in an installed external player.

**Red** on the seek bar shows elapsed video. **Green** marks time ranges
loaded by the player, including separate ranges after a seek. The buffered
seconds count stops at the first gap ahead of the playhead. Click or drag
to seek. Press **Space** to pause or resume, **← / →** to jump 10 seconds,
**M** to mute and **F** for fullscreen. **Esc** leaves fullscreen or returns
to the library. On macOS, fullscreen shows only the video; move the mouse or
press **Tab** to bring the controls back for two seconds. Playback continues in the background until you close the player
with **×**. Select the play icon in the stream monitor to return to the video.

The player receives a temporary, file-specific localhost URL. Torrent Desktop
starts with a speed-dependent target of 4–64 MiB of contiguous verified video,
limited to the file size. During playback it adjusts read-ahead every second,
aiming for roughly 60–120 seconds (32–256 MiB) ahead of the player's requests.
A speed drop increases the target quickly. Sustained recovery reduces it gradually.
The reserve uses downloaded pieces on disk.

The library stream monitor shows the same buffered seconds as the built-in
player. During startup or external playback it estimates seconds from contiguous
verified pieces in the read-ahead window. The bar tracks the reserve target.
Choose **Float** for a compact always-on-top window, **Dock** to return it,
or **Stop stream** to disconnect the player and keep downloading.

**Speed sufficient** means the torrent is downloading at least 25% faster than
estimated demand. **Little headroom** means it currently keeps up with less margin.
**Too slow** means it falls short. The built-in player uses the file size and duration
to estimate average demand. During startup, for MP4 and MOV with a readable movie
header in the first 4 KiB the app uses duration to estimate average bitrate.
Otherwise it assumes an hour of video and refines the estimate using the player's
read rate. Seeking starts a new read window. Other files in the torrent can
contribute to the speed estimate, and missing pieces can still cause stalls.

The entire torrent continues downloading, including other episodes,
even after you close the player or cancel startup. Starting another stream,
pausing or removing the torrent, or quitting Torrent Desktop ends the stream.
The temporary URL stays active while the stream is open, including during pauses.

## Build and run

### macOS (Apple Silicon)

Requires macOS, Rust, Xcode's command line tools, Python 3.10 or later, and
[Ninja](https://ninja-build.org) (`brew install ninja`). The first build downloads
and compiles a trimmed [FFmpeg](https://ffmpeg.org) and
[dav1d](https://www.videolan.org/projects/dav1d.html), which takes a few minutes.
The result is kept in `.tools/ffmpeg` until `scripts/build-ffmpeg.sh` changes.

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
