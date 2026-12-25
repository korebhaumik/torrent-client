mod buffer;
mod mp4;
use crate::model::{BufferStats, StreamStatus};
use anyhow::{Context, Result, bail};
use librqbit::ManagedTorrent;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{io::SeekFrom, path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time::timeout,
};

pub(crate) fn video_type(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => "video/mp4",
            "mkv" => "video/x-matroska",
            "webm" => "video/webm",
            "avi" => "video/x-msvideo",
            "mov" => "video/quicktime",
            "ts" | "m2ts" => "video/mp2t",
            "mpeg" | "mpg" => "video/mpeg",
            "wmv" => "video/x-ms-wmv",
            _ => return None,
        },
    )
}

struct Video {
    torrent: Arc<ManagedTorrent>,
    index: usize,
    length: u64,
    offset: u64,
    piece_size: u64,
    media_rate: Option<u64>,
    mime: &'static str,
    path: String,
}

impl Video {
    fn new(torrent: Arc<ManagedTorrent>, index: usize) -> Result<Self> {
        let meta = torrent
            .metadata
            .load_full()
            .context("Waiting for metadata")?;
        let file = meta
            .file_infos
            .get(index)
            .context("Video no longer available")?;
        let mime = video_type(&file.relative_filename).context("Unsupported video type")?;
        if file.len == 0 {
            bail!("Empty video file");
        }
        // Keep only the recognized suffix so native decoders can identify the
        // container without putting the torrent path in the local URL.
        let suffix = file
            .relative_filename
            .extension()
            .and_then(|s| s.to_str())
            .context("Missing video extension")?
            .to_ascii_lowercase();
        let token = rand::random::<u128>();
        Ok(Self {
            torrent,
            index,
            length: file.len,
            offset: file.offset_in_torrent,
            media_rate: None,
            piece_size: meta.lengths.default_piece_length().into(),
            mime,
            path: format!("/{token:032x}/video.{suffix}"),
        })
    }

    async fn serve(
        self: Arc<Self>,
        listener: TcpListener,
        progress: watch::Sender<StreamStatus>,
    ) -> Result<()> {
        let mut clients = JoinSet::new();
        let mut reports = Vec::new();
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        progress.send_replace(StreamStatus::Waiting);
        loop {
            tokio::select! {
                accepted = listener.accept(), if clients.len() < 8 => {
                    let (socket, _) = accepted?;
                    let (tx,rx) = watch::channel(None);
                    reports.push(rx);
                    clients.spawn(self.clone().respond(socket,tx));
                }
                _ = progress.closed() => return Ok(()),
                Some(_) = clients.join_next(), if !clients.is_empty() => {
                    reports.retain(|rx| rx.has_changed().is_ok());
                    if reports.is_empty() { progress.send_replace(StreamStatus::Waiting); }
                }
                _ = tick.tick(), if !clients.is_empty() => {
                    // Prefer the latest active seek. HEAD requests and completed
                    // index probes must not overwrite the main video's readings.
                    let latest = reports.iter().rev().filter(|rx| rx.has_changed().is_ok())
                        .find_map(|rx| *rx.borrow());
                    progress.send_replace(latest.map_or(StreamStatus::Waiting, StreamStatus::Streaming));
                }

            }
        }
    }

    async fn respond(
        self: Arc<Self>,
        mut socket: TcpStream,
        report: watch::Sender<Option<BufferStats>>,
    ) -> Result<()> {
        let mut buf = vec![0; 16384];
        let size = timeout(Duration::from_secs(5), async {
            let mut size = 0;
            while !buf[..size].windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf[size..]).await?;
                if n == 0 {
                    bail!("Incomplete or oversized request");
                }
                size += n;
            }
            Ok::<_, anyhow::Error>(size)
        })
        .await??;
        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut request = httparse::Request::new(&mut headers);
        if request.parse(&buf[..size])?.is_partial() {
            bail!("Incomplete player request");
        }
        if request.path != Some(&self.path) || !matches!(request.method, Some("HEAD" | "GET")) {
            socket
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                )
                .await?;
            return Ok(());
        }
        let length = self.length;
        let range = request
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("range"));
        let (start, end, status, extra) = if let Some(header) = range {
            let Some((first, last)) = byte_range(header.value, length) else {
                socket.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{length}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await?;
                return Ok(());
            };
            (
                first,
                last,
                "206 Partial Content",
                format!("Content-Range: bytes {first}-{last}/{length}\r\n"),
            )
        } else {
            (0, length - 1, "200 OK", String::new())
        };
        let remaining = end - start + 1;
        socket.write_all(format!("HTTP/1.1 {status}\r\n{extra}Accept-Ranges: bytes\r\nContent-Type: {}\r\nContent-Length: {remaining}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",self.mime).as_bytes()).await?;
        if request.method == Some("HEAD") {
            return Ok(());
        }

        let cursor = AtomicU64::new(start);
        // Closing this range (including a seek) also drops its read-ahead reader.
        let send = self.send_range(socket, start, remaining, &cursor);
        tokio::pin!(send);
        tokio::select! {
            result = &mut send => result,
            // Optional read-ahead must never interrupt the primary reader.
            _ = self.prefetch(&cursor, end, &report) => send.await,
        }
    }

    async fn send_range(
        &self,
        mut socket: TcpStream,
        start: u64,
        mut remaining: u64,
        cursor: &AtomicU64,
    ) -> Result<()> {
        let mut reader = self.torrent.clone().stream(self.index)?;
        reader.seek(SeekFrom::Start(start)).await?;
        let mut block = vec![0; 128 * 1024];
        let mut probe = [0];
        while remaining > 0 {
            let limit = remaining.min(block.len() as u64) as usize;
            let n = tokio::select! {
                // Drop obsolete piece priorities immediately when the player seeks.
                _ = socket.read(&mut probe) => return Ok(()),
                n = timeout(Duration::from_secs(120),reader.read(&mut block[..limit])) => n??,
            };
            if n == 0 {
                bail!("Unexpected end of stream");
            }
            timeout(Duration::from_secs(120), socket.write_all(&block[..n])).await??;
            remaining -= n as u64;
            cursor.fetch_add(n as u64, Ordering::Relaxed);
        }
        Ok(())
    }
}

fn byte_range(value: &[u8], length: u64) -> Option<(u64, u64)> {
    let last = length.checked_sub(1)?;
    let (left, right) = std::str::from_utf8(value)
        .ok()?
        .strip_prefix("bytes=")?
        .split_once('-')?;
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    if left.is_empty() {
        let suffix = number(right)?;
        return (suffix > 0).then_some((length.saturating_sub(suffix), last));
    }
    let start = number(left)?;
    let end = if right.is_empty() {
        last
    } else {
        number(right)?.min(last)
    };
    (start <= end).then_some((start, end))
}

pub(crate) async fn play(
    torrent: Arc<ManagedTorrent>,
    index: usize,
    progress: watch::Sender<StreamStatus>,
    endpoint: tokio::sync::oneshot::Sender<String>,
) -> Result<()> {
    let mut video = Video::new(torrent, index)?;

    tokio::select! {
        _ = progress.closed() => return Ok(()),
        result = video.buffer(&progress) => result?,
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    if progress.is_closed() {
        return Ok(());
    }
    let url = format!("http://{}{}", listener.local_addr()?, video.path);
    if endpoint.send(url).is_err() {
        return Ok(());
    }
    Arc::new(video).serve(listener, progress).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use librqbit::{AddTorrent, AddTorrentOptions, Session, SessionOptions};
    use sha1::{Digest, Sha1};

    #[test]
    fn ranges_follow_player_seek_requests() {
        assert_eq!(byte_range(b"bytes=4-", 10), Some((4, 9)));
        assert_eq!(byte_range(b"bytes=-2", 10), Some((8, 9)));
        assert_eq!(byte_range(b"bytes=0-99", 10), Some((0, 9)));
        for invalid in [
            "bytes=-0",
            "bytes=10-",
            "bytes=4-2",
            "bytes=1-2,4-5",
            "bytes=+1-",
            "other=1-",
        ] {
            assert_eq!(byte_range(invalid.as_bytes(), 10), None);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rolling_reserve_waits_for_a_gap_beyond_the_normal_window() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mib = 1024 * 1024;
        let length = 40 * mib;
        let mut bytes =
            format!("d4:infod6:lengthi{length}e4:name8:test.mp412:piece lengthi{mib}e6:pieces800:")
                .into_bytes();
        let piece = vec![42u8; mib];
        bytes.extend(Sha1::digest(&piece).repeat(40));
        bytes.extend(b"ee");
        let mut file = std::fs::File::create(temp.path().join("test.mp4"))?;
        for i in 0..40 {
            if i == 35 {
                std::io::Write::write_all(&mut file, &vec![0; mib])?;
            } else {
                std::io::Write::write_all(&mut file, &piece)?;
            }
        }
        drop(file);
        let session = Session::new_with_opts(
            temp.path().into(),
            SessionOptions {
                disable_dht: true,
                disable_dht_persistence: true,
                ..Default::default()
            },
        )
        .await?;
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(bytes),
                Some(AddTorrentOptions {
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await?
            .into_handle()
            .context("Expected a torrent handle")?;
        timeout(Duration::from_secs(10), handle.wait_until_initialized()).await??;
        let mut video = Video::new(handle, 0)?;
        let (tx, rx) = watch::channel(StreamStatus::Preparing);
        timeout(Duration::from_secs(2), video.buffer(&tx)).await??;
        assert!(matches!(*rx.borrow(), StreamStatus::Buffering(stats) if stats.fraction() == 1.0));
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let video = Arc::new(video);
        let url = format!("http://{}{}", listener.local_addr()?, video.path);
        let task = tokio::spawn(video.clone().serve(listener, tx));
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()?;
        // Hold the socket open without draining it, like a player's bounded cache.
        let response = client.get(url).send().await?;
        let mut rx = rx;
        let sample = *timeout(
            Duration::from_secs(5),
            rx.wait_for(|status| matches!(status, StreamStatus::Streaming(_))),
        )
        .await??;
        let StreamStatus::Streaming(sample) = sample else {
            anyhow::bail!("Expected active range");
        };
        assert!(sample.buffered > 0 && sample.buffered <= 35 * mib as u64);
        assert!(sample.seconds() > 0 && sample.seconds() <= 140);
        assert!(!sample.through_end);
        drop(response);
        drop(rx);
        timeout(Duration::from_secs(3), task).await???;
        // A seek past the gap must be independent of the old reserve.
        let mut reader = video.torrent.clone().stream(0)?;
        reader.seek(SeekFrom::Start(37 * mib as u64)).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), reader.read_u8()).await??,
            42
        );
        session.stop().await;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn selected_episode_serves_verified_ranges_while_incomplete() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("Series");
        std::fs::create_dir_all(&root)?;
        let data: Vec<u8> = (0..49152).map(|i| (i % 251) as u8).collect();
        let mut torrent = b"d4:infod5:filesld6:lengthi123e4:pathl5:a.txteed6:lengthi49029e4:pathl5:b.MKVeee4:name6:Series12:piece lengthi16384e6:pieces60:".to_vec();
        for piece in data.chunks(16384) {
            torrent.extend(Sha1::digest(piece));
        }
        torrent.extend(b"ee");
        std::fs::write(root.join("a.txt"), &data[..123])?;
        let mut partial = data[123..].to_vec();
        partial[16384 - 123..32768 - 123].fill(0);
        std::fs::write(root.join("b.MKV"), partial)?;
        let session = Session::new_with_opts(
            temp.path().into(),
            SessionOptions {
                disable_dht: true,
                disable_dht_persistence: true,
                ..Default::default()
            },
        )
        .await?;
        let torrent = session
            .add_torrent(
                AddTorrent::from_bytes(torrent),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(root.to_string_lossy().into_owned()),
                    ..Default::default()
                }),
            )
            .await?
            .into_handle()
            .unwrap();
        timeout(Duration::from_secs(10), torrent.wait_until_initialized()).await??;
        assert!(!torrent.stats().finished);
        assert!(Video::new(torrent.clone(), 0).is_err());
        let mut video = Video::new(torrent, 1)?;
        let (tx, mut rx) = watch::channel(StreamStatus::Preparing);
        assert!(
            timeout(Duration::from_millis(150), video.buffer(&tx))
                .await
                .is_err()
        );
        // Only the verified prefix counts, even though the last piece is available.
        assert!(
            matches!(*rx.borrow(), StreamStatus::Buffering(stats) if stats.buffered == 16384 - 123 && stats.target == 49029)
        );
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let base = format!("http://{}", listener.local_addr()?);
        let url = format!("{base}{}", video.path);
        let task = tokio::spawn(Arc::new(video).serve(listener, tx));
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()?;
        assert_eq!(client.get(&base).send().await?.status(), 404);
        let head = client.head(&url).send().await?;
        assert_eq!(head.headers()["content-length"], "49029");
        assert_eq!(head.headers()["content-type"], "video/x-matroska");
        let range = |value| client.get(&url).header("Range", value).send();
        assert_eq!(range("bytes=49029-").await?.status(), 416);
        let first = range("bytes=0-200").await?;
        assert_eq!(first.status(), 206);
        assert_eq!(first.headers()["content-range"], "bytes 0-200/49029");
        assert_eq!(first.bytes().await?.as_ref(), &data[123..324]);
        let hole = range("bytes=16384-16400").await?;
        timeout(
            Duration::from_secs(3),
            rx.wait_for(|state| {
                matches!(state,
                    StreamStatus::Streaming(stats) if stats.buffered == 0 && !stats.through_end
                )
            }),
        )
        .await??;
        assert!(
            timeout(Duration::from_millis(150), hole.bytes())
                .await
                .is_err()
        );
        assert_eq!(
            range("bytes=-100").await?.bytes().await?.as_ref(),
            &data[49052..]
        );
        timeout(
            Duration::from_secs(3),
            rx.wait_for(|state| matches!(state, StreamStatus::Waiting)),
        )
        .await??;
        drop(rx);
        timeout(Duration::from_secs(3), task).await???;
        session.stop().await;
        Ok(())
    }
}
