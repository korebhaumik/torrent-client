mod cinema;
mod details;
mod dialogs;
mod discover;
mod library;
mod monitor;
mod playback;
mod shell;

use crate::{
    config::{Paths, Settings},
    engine::{Command, Engine},
    model::*,
    search::SearchClient,
};
use eframe::egui::*;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::design::*;
use shell::footer;

/// Seconds of transfer-rate history kept for the stat sparklines.
const HISTORY_LEN: usize = 60;

pub struct TorrentApp {
    engine: Engine,
    paths: Paths,
    settings: Settings,
    _lock: std::fs::File,
    configured_theme: Option<bool>,
    view: String,
    /// The page whose scroll position is current.
    scrolled_view: String,
    filter: String,
    query: String,
    add_open: bool,
    file_tab: bool,
    magnet_input: String,
    selected_file: Option<PathBuf>,
    adding: bool,
    add_error: Option<String>,
    add_focus: bool,
    playback: Option<(String, Instant)>,
    monitor: Option<monitor::Monitor>,
    selected: Option<String>,
    result_detail: Option<SearchResult>,
    deleting: Option<Torrent>,
    delete_files: bool,
    settings_open: bool,
    notice: Option<(String, bool, Instant)>,
    search_query: String,
    source: String,
    response: SearchResponse,
    search_due: Option<Instant>,
    searching: bool,
    search_client: SearchClient,
    runtime: tokio::runtime::Runtime,
    search_tx: mpsc::Sender<(u64, SearchResponse)>,
    search_rx: mpsc::Receiver<(u64, SearchResponse)>,
    search_id: u64,
    search_task: Option<tokio::task::JoinHandle<()>>,
    history: VecDeque<(f64, f64)>,
    history_sampled: Instant,
}

impl TorrentApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Paths,
        settings: Settings,
        lock: std::fs::File,
    ) -> anyhow::Result<Self> {
        cc.egui_ctx.set_fonts(fonts());
        let (search_tx, search_rx) = mpsc::channel();
        Ok(Self {
            engine: Engine::start(paths.clone(), settings.clone()),
            paths,
            settings,
            _lock: lock,
            configured_theme: None,
            view: "library".into(),
            scrolled_view: String::new(),
            filter: "all".into(),
            query: String::new(),
            add_open: false,
            file_tab: false,
            magnet_input: String::new(),
            selected_file: None,
            adding: false,
            add_error: None,
            add_focus: false,
            playback: None,
            monitor: None,
            selected: None,
            result_detail: None,
            deleting: None,
            delete_files: false,
            settings_open: false,
            notice: None,
            search_query: String::new(),
            source: "all".into(),
            response: SearchResponse::default(),
            search_due: None,
            searching: false,
            search_client: SearchClient::new()?,
            runtime: tokio::runtime::Runtime::new()?,
            search_tx,
            search_rx,
            search_id: 0,
            search_task: None,
            history: VecDeque::with_capacity(HISTORY_LEN),
            history_sampled: Instant::now(),
        })
    }
    fn open_add(&mut self) {
        self.add_open = true;
        self.add_focus = true;
        self.add_error = None;
    }
    fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((text.into(), error, Instant::now()));
    }
    fn persist_settings(&mut self) {
        if let Err(e) = self.paths.save_settings(&self.settings) {
            self.notice(e.to_string(), true);
        }
    }
    fn record_history(&mut self, s: &Snapshot) {
        if self.history_sampled.elapsed() < Duration::from_secs(1) && !self.history.is_empty() {
            return;
        }
        self.history_sampled = Instant::now();
        if self.history.len() == HISTORY_LEN {
            self.history.pop_front();
        }
        self.history.push_back((s.down(), s.up()));
    }

    fn toggle(&self, t: &Torrent) {
        self.engine.send(if t.paused || t.error.is_some() {
            Command::Resume(t.hash.clone())
        } else {
            Command::Pause(t.hash.clone())
        });
    }
    fn open_path(&mut self, path: &std::path::Path) {
        if let Err(e) = open::that(path) {
            self.notice(format!("Cannot open {}: {e}", path.display()), true);
        }
    }
    fn schedule_search(&mut self) {
        self.search_id += 1;
        if let Some(task) = self.search_task.take() {
            task.abort();
        }
        self.search_due = Some(Instant::now() + Duration::from_millis(400));
        self.searching = self.search_query.trim().len() >= 2;
        if !self.searching {
            self.response = SearchResponse::default();
        }
    }
    fn search_if_due(&mut self, ctx: &Context) {
        if self.search_due.is_none_or(|due| Instant::now() < due) {
            return;
        }
        self.search_due = None;
        if self.search_query.trim().len() < 2 {
            return;
        }
        let client = self.search_client.clone();
        let query = self.search_query.clone();
        let source = self.source.clone();
        let tx = self.search_tx.clone();
        let ctx = ctx.clone();
        let id = self.search_id;
        self.search_task = Some(self.runtime.spawn(async move {
            let response = client.search(&query, &source).await;
            let _ = tx.send((id, response));
            ctx.request_repaint();
        }));
    }
}

impl eframe::App for TorrentApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let p = Palette::new(self.settings.light);
        if self.configured_theme != Some(self.settings.light) {
            ctx.set_style(style(p));
            self.configured_theme = Some(self.settings.light);
        }
        while let Ok(result) = self.engine.notices.try_recv() {
            match result {
                Ok(message) => {
                    if self.adding
                        && matches!(message.as_str(), "Torrent added" | "Torrent file added")
                    {
                        self.adding = false;
                        self.add_open = false;
                        self.magnet_input.clear();
                        self.selected_file = None;
                    }
                    self.notice(message, false);
                }
                Err(error) => {
                    if self.adding {
                        self.add_error = Some(error.clone());
                    }
                    self.adding = false;
                    self.notice(error, true);
                }
            }
        }
        while let Ok((id, response)) = self.search_rx.try_recv() {
            if id == self.search_id {
                self.response = response;
                self.searching = false;
            }
        }
        self.search_if_due(ctx);
        let snapshot = self.engine.snapshot();
        if self.player_screen(ctx, _frame, &snapshot, p) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) && !self.adding {
            if self.add_open {
                self.add_open = false;
            } else {
                self.open_add();
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|memory| {
                memory.request_focus(Id::new(if self.view == "discover" {
                    "discovery-search"
                } else {
                    "library-filter"
                }))
            });
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) && !self.adding {
            self.settings_open = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) && !self.adding {
            self.open_add();
            self.file_tab = true;
            self.choose_torrent_file();
        }
        let dropped: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            if self.adding {
                continue;
            }
            if path.extension().is_some_and(|e| e == "torrent") {
                self.selected_file = Some(path);
                self.file_tab = true;
                self.open_add();
            } else {
                self.notice("Choose a .torrent file", true);
            }
        }
        self.record_history(&snapshot);
        self.header(ctx, &snapshot, p);
        self.deck(ctx, &snapshot, p);
        self.stream_monitor(ctx, &snapshot, p);
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg))
            .show(ctx, |ui| {
                let mut page = ScrollArea::vertical()
                    .id_salt(("content", &self.view))
                    .auto_shrink([false, false]);
                // Each page opens at its heading, not where it was last left.
                if self.scrolled_view != self.view {
                    self.scrolled_view.clone_from(&self.view);
                    page = page.vertical_scroll_offset(0.0);
                }
                page.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let page = ui.available_height();
                    let top = ui.cursor().top();
                    ticker(ui);
                    if self.view == "discover" {
                        self.discover(ui, &snapshot, p);
                    } else {
                        self.library(ui, &snapshot, p);
                    }
                    footer(ui, top + page, p);
                });
            });
        self.notice_card(ctx, p);
        if self.playback.is_some() {
            self.playback_modal(ctx, &snapshot, p);
        } else if self.deleting.is_some() {
            self.delete_modal(ctx, p);
        } else if self.add_open {
            self.add_modal(ctx, p);
        } else if self.settings_open {
            self.preferences(ctx, p);
        } else {
            self.drawer(ctx, &snapshot, p);
        }
        ctx.request_repaint_after(Duration::from_millis(if self.searching {
            100
        } else {
            500
        }));
    }
    fn clear_color(&self, visuals: &Visuals) -> [f32; 4] {
        // Match the canvas so no dark seams show between panels in light mode.
        visuals.panel_fill.to_normalized_gamma_f32()
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(task) = self.search_task.take() {
            task.abort();
        }
        self.monitor = None;
        self.engine.shutdown();
    }
}
