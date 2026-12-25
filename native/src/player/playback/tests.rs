use super::*;
use std::{
    io::{Read as _, Write as _},
    net::{TcpListener, TcpStream},
    path::Path,
};

/// Serves one file with ranges, like the torrent stream. Bytes from `limit` on
/// are withheld until it is raised, like a piece that is still downloading.
struct Server {
    url: String,
    limit: Arc<AtomicU64>,
    /// Drop the next connection after this many bytes.
    cut: Arc<AtomicU64>,
}

impl Server {
    fn new(data: Vec<u8>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/video", listener.local_addr()?);
        let limit = Arc::new(AtomicU64::new(u64::MAX));
        let cut = Arc::new(AtomicU64::new(0));
        let (data, hold, drop) = (Arc::new(data), limit.clone(), cut.clone());
        thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let (data, hold, drop) = (data.clone(), hold.clone(), drop.clone());
                thread::spawn(move || respond(socket, &data, &hold, &drop));
            }
        });
        Ok(Self { url, limit, cut })
    }
}

fn respond(
    mut socket: TcpStream,
    data: &[u8],
    limit: &AtomicU64,
    cut: &AtomicU64,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        socket.read_exact(&mut byte)?;
        request.push(byte[0]);
    }
    let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
    let start: usize = request
        .split_once("range: bytes=")
        .and_then(|(_, range)| range.split('-').next()?.parse().ok())
        .unwrap_or(0);
    let total = data.len();
    write!(
        socket,
        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        total - 1,
        total - start
    )?;
    let cut = match cut.swap(0, SeqCst) {
        0 => total,
        cut => start + cut as usize,
    };
    let mut at = start;
    while at < total.min(cut) {
        let end = total.min(cut).min(at + 1024);
        if end as u64 > limit.load(SeqCst) {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        socket.write_all(&data[at..end])?;
        at = end;
    }
    Ok(())
}

/// Consumes sound at the real rate and remembers the loudest sample.
struct Silent {
    running: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
}

impl Device for Silent {
    fn run(&mut self, run: bool) {
        self.running.store(run, SeqCst);
    }
}
impl Drop for Silent {
    fn drop(&mut self) {
        self.closed.store(true, SeqCst);
    }
}

struct Playing {
    shared: Arc<Shared>,
    peak: Arc<Mutex<f32>>,
}

impl Playing {
    fn new(url: &str) -> Result<Self> {
        let peak = Arc::new(Mutex::new(0.0f32));
        let loudest = peak.clone();
        let shared = Shared::start(url, move |fill| {
            let running = Arc::new(AtomicBool::new(false));
            let closed = Arc::new(AtomicBool::new(false));
            let (run, stop) = (running.clone(), closed.clone());
            thread::spawn(move || {
                let mut buffer = [0.0; 960];
                let mut next = Instant::now();
                while !stop.load(SeqCst) {
                    next = (next + Duration::from_millis(10)).max(Instant::now());
                    thread::sleep(next - Instant::now());
                    if run.load(SeqCst) {
                        fill(&mut buffer, 0.0);
                        let mut peak = loudest.lock().unwrap();
                        *peak = buffer.iter().fold(*peak, |a, b| a.max(b.abs()));
                    }
                }
            });
            Ok(Box::new(Silent { running, closed }))
        })?;
        Ok(Self { shared, peak })
    }

    fn fixture(name: &str) -> Result<(Self, Server)> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
        let server = Server::new(std::fs::read(path.join(name))?)?;
        Ok((Self::new(&server.url)?, server))
    }

    /// Poll like the UI does until `test` passes.
    fn until(&self, what: &str, test: impl Fn(&mut State, &Timeline) -> bool) -> Result<()> {
        let start = Instant::now();
        loop {
            let mut state = self.shared.lock();
            state.tick();
            if let Some(error) = &state.error {
                bail!("{what}: {error}");
            }
            let timeline = state.timeline();
            if test(&mut state, &timeline) {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(20) {
                bail!(
                    "{what}: timed out at {:.2} s, waiting {}, paused {}",
                    timeline.position,
                    timeline.waiting,
                    timeline.paused
                );
            }
            drop(state);
            thread::sleep(Duration::from_millis(4));
        }
    }

    fn shows(&self, channel: usize) -> Result<()> {
        self.until(&format!("color {channel}"), |state, timeline| {
            let Some(picture) = state.picture() else {
                return false;
            };
            let size = picture.image.size;
            let pixel = picture.image.pixels[size[0] * (size[1] / 2) + size[0] / 2];
            let pixel = pixel.to_array();
            !timeline.waiting
                && (0..3).all(|c| {
                    if c == channel {
                        pixel[c] > 225
                    } else {
                        pixel[c] < 30
                    }
                })
        })
    }

    fn position(&self) -> f64 {
        self.shared.lock().timeline().position
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.shared.close();
    }
}

// Every fixture shows red, green, then blue for one second each.
fn plays(name: &str) -> Result<()> {
    let (player, _server) = Playing::fixture(name)?;
    player.shows(0)?;
    let duration = player.shared.lock().timeline().duration;
    if !(2.7..3.3).contains(&duration) {
        bail!("Wrong duration {duration}");
    }
    let started = Instant::now();
    player.shows(1)?;
    // Playback follows real time rather than running as fast as it decodes.
    if started.elapsed() < Duration::from_millis(500) {
        bail!("Green appeared after {:?}", started.elapsed());
    }
    let position = player.position();
    if !(0.9..1.4).contains(&position) {
        bail!("Green appeared at {position}");
    }
    for (at, color) in [(2.5, 2), (0.2, 0), (1.5, 1)] {
        player.shared.seek(at);
        player.shows(color)?;
        let position = player.position();
        if (position - at).abs() > 0.3 {
            bail!("Seek to {at} reached {position}");
        }
    }
    player.until("end", |_, t| t.paused && t.position == t.duration)?;
    let loud = *player.peak.lock().unwrap() > 0.05;
    if loud == name.contains("silent") {
        bail!("Unexpected sound state: {loud}");
    }
    Ok(())
}

#[test]
fn every_supported_format_plays_seeks_and_finishes() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
    let names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    assert!(names.len() >= 16);
    let mut failures = Vec::new();
    for group in names.chunks(8) {
        thread::scope(|scope| {
            let runs: Vec<_> = group
                .iter()
                .map(|name| (name, scope.spawn(|| plays(name))))
                .collect();
            for (name, run) in runs {
                if let Err(error) = run.join().unwrap() {
                    failures.push(format!("{name}: {error}"));
                }
            }
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn missing_pieces_buffer_and_a_seek_escapes_the_stall() -> Result<()> {
    // Red, green, then blue for four seconds each.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/extra/twelve-seconds.mkv");
    let data = std::fs::read(path)?;
    let size = data.len() as u64;
    let server = Server::new(data)?;
    let player = Playing::new(&server.url)?;
    player.shows(0)?;
    // The first seek loads the index from the end of the file, which the torrent
    // engine fetches early. From then on only the first 9 s are available.
    player.shared.seek(1.0);
    player.shows(0)?;
    server.limit.store(size * 3 / 4, SeqCst);
    player.shared.seek(6.5);
    player.shows(1)?;
    player.until("stall", |_, t| t.waiting && t.position > 8.0)?;
    let stalled = player.position();
    assert!(stalled < 10.0);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(player.position(), stalled);
    // The blocked read must be cancelled for this seek to finish.
    player.shared.seek(0.2);
    player.shows(0)?;
    // A seek into the missing part waits there until the data arrives.
    player.shared.seek(11.0);
    thread::sleep(Duration::from_millis(300));
    assert!(player.shared.lock().timeline().waiting);
    server.limit.store(u64::MAX, SeqCst);
    player.shows(2)?;
    player.until("end", |_, t| t.paused && t.position == t.duration)
}

#[test]
fn dropped_connections_resume_and_pausing_holds_the_position() -> Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/h264-truehd.mkv");
    let server = Server::new(std::fs::read(path)?)?;
    server.cut.store(60_000, SeqCst);
    let player = Playing::new(&server.url)?;
    player.shows(0)?;
    player.shared.pause(true);
    let position = player.position();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(player.position(), position);
    // A seek shows its picture while playback stays paused.
    player.shared.seek(1.5);
    player.shows(1)?;
    assert!(player.shared.lock().timeline().paused);
    player.shared.pause(false);
    player.until("end", |_, t| t.paused && t.position == t.duration)?;
    player.shared.seek(0.0);
    player.shared.pause(false);
    player.shows(0)
}

#[test]
fn closing_a_stalled_video_stops_every_thread() -> Result<()> {
    let (player, server) = Playing::fixture("extra/twelve-seconds.mkv")?;
    player.shows(0)?;
    server.limit.store(0, SeqCst);
    player.shared.seek(5.0);
    let shared = player.shared.clone();
    drop(player);
    let start = Instant::now();
    while Arc::strong_count(&shared) > 1 {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "Threads still run"
        );
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[test]
fn hdr_white_is_mapped_to_a_bright_picture() -> Result<()> {
    // Without tone mapping, 203-nit white decodes to a dull grey of 146.
    let (player, _server) = Playing::fixture("extra/hdr-white.mkv")?;
    player.until("white", |state, _| {
        state
            .picture()
            .is_some_and(|p| (165..240).contains(&p.image.pixels[0].r()))
    })
}

#[test]
fn unreadable_files_report_an_error() -> Result<()> {
    let server = Server::new(b"This is not a video. ".repeat(500))?;
    let player = Playing::new(&server.url)?;
    let result = player.until("open", |_, _| false).unwrap_err().to_string();
    assert!(result.contains("Cannot read this video file"), "{result}");
    Ok(())
}

#[test]
fn sound_stays_aligned_across_gaps_and_late_samples() {
    let mut state = State::new();
    let tenth = (RATE / 10.0) as usize;
    // 0.1 s of sound, 0.1 s missing, then 0.1 s of sound.
    state.add_sound(0.0, &vec![0.5; tenth * 2]);
    state.add_sound(0.2, &vec![0.25; tenth * 2]);
    let mut out = vec![0.0; tenth * 2 * 4];
    state.mix(&mut out);
    let level = |out: &[f32], i: usize| out[(i * tenth + tenth / 2) * 2];
    assert_eq!([0, 1, 2, 3].map(|i| level(&out, i)), [0.5, 0.0, 0.25, 0.0]);
    assert!((state.cursor - 0.4).abs() < 1e-9);
    // Samples for time that already passed are skipped, not played late.
    state.add_sound(0.3, &vec![1.0; tenth * 4]);
    out.fill(0.0);
    state.mix(&mut out);
    assert_eq!(level(&out, 0), 1.0);
    assert_eq!(level(&out, 1), 0.0);
}

#[test]
fn a_track_that_ends_early_does_not_hold_back_the_other() {
    let mut state = State::new();
    state.video.present = true;
    state.audio.present = true;
    state.video.end = 12.0;
    state.audio.end = 10.0;
    assert_eq!(state.read_until(), 10.0);
    state.video.end = 20.0;
    assert_eq!(state.read_until(), 20.0);
    state.pictures.push_back(Picture {
        time: 19.0,
        image: Arc::new(ColorImage::default()),
        aspect: 1.0,
        serial: 1,
    });
    assert!(!state.starved(14.0));
    assert!(state.starved(16.0));
}
