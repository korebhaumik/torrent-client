mod cache;
mod matching;
mod parsing;

use cache::SearchCache;
use matching::Query;
pub use matching::tokens;
pub use parsing::{clean_html, size_bytes};
use parsing::{fitgirl_row, fitgirl_rss, n, s, valid_hash};

use crate::model::{SearchResponse, SearchResult, magnet};
use anyhow::{Context, Result, bail};
use futures::{
    future::join_all,
    stream::{FuturesUnordered, StreamExt},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// YTS serves its API from a separate host; the site itself is the fallback.
const YTS_SITE: &str = "https://yts.pw";
const YTS_MIRRORS: [&str; 2] = ["https://movies-api.accel.li", YTS_SITE];
/// Pirate Bay categories for standard and HD TV shows.
const PIRATEBAY_TV: &str = "205,208";
/// Primary domain and mirrors published by EZTV at <https://eztvstatus.org>.
const EZTV_MIRRORS: [&str; 3] = ["https://eztvx.to", "https://eztv1.xyz", "https://eztv.wf"];

#[derive(Clone)]
pub struct SearchClient {
    client: reqwest::Client,
    base: Option<String>,
    cache: Arc<Mutex<SearchCache>>,
}

impl SearchClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder().timeout(Duration::from_secs(10))
                // Blocked hosts never answer, so move on to the next mirror quickly.
                .connect_timeout(Duration::from_secs(3))
                .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/124.0.0.0 Safari/537.36")
                .build()?, base:std::env::var("TORRENT_SEARCH_BASE").ok(), cache:Default::default(),
        })
    }
    fn endpoint(&self, source: &str, production: &str, path: &str) -> String {
        match &self.base {
            Some(base) => format!("{}/{source}{path}", base.trim_end_matches('/')),
            None => format!("{production}{path}"),
        }
    }
    async fn text(&self, url: String, query: &[(&str, &str)]) -> Result<String> {
        let mut res = self
            .client
            .get(&url)
            .query(query)
            .send()
            .await?
            .error_for_status()?;
        let mut data = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            if data.len() + chunk.len() > 8 * 1024 * 1024 {
                bail!("Search response exceeds 8 MB");
            }
            data.extend_from_slice(&chunk);
        }
        String::from_utf8(data).context("Search returned invalid text")
    }
    async fn json(&self, url: String, query: &[(&str, &str)]) -> Result<Value> {
        serde_json::from_str(&self.text(url, query).await?)
            .context("Search provider returned invalid JSON")
    }
    pub async fn search(&self, query: &str, source: &str) -> SearchResponse {
        let query = query.trim();
        if query.len() < 2 {
            return SearchResponse::default();
        }
        let key = format!("{source}:{}", query.to_lowercase());
        if let Some(cached) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key, Instant::now())
        {
            return cached;
        }
        let sources = if source == "all" {
            vec!["piratebay", "fitgirl", "yts", "tv"]
        } else {
            vec![source]
        };
        let responses = join_all(sources.iter().map(|source| async move {
            let result = tokio::time::timeout(Duration::from_secs(35), async {
                match *source {
                    "piratebay" => self.piratebay(query, "0").await,
                    "fitgirl" => self.fitgirl(query).await,
                    "yts" => self.yts(query).await,
                    "tv" => self.tv(query).await,
                    _ => anyhow::bail!("Unknown search source"),
                }
            })
            .await;
            (*source, result.map_err(anyhow::Error::from).and_then(|r| r))
        }))
        .await;
        let mut response = SearchResponse::default();
        for (source, result) in responses {
            match result {
                Ok(mut rows) => response.results.append(&mut rows),
                Err(e) => response
                    .warnings
                    .push(format!("{}: {e}", source_name(source))),
            }
        }
        // "All" already includes Pirate Bay, so only a TV search needs the fallback.
        if source == "tv"
            && let Some(warning) = response.warnings.first_mut()
        {
            match self.piratebay(query, PIRATEBAY_TV).await {
                Ok(rows) => {
                    response.results = rows;
                    warning.push_str(". Showing Pirate Bay TV results instead");
                }
                Err(e) => warning.push_str(&format!(". Pirate Bay TV search also failed: {e}")),
            }
        }
        response.results = Query::new(query).rank(response.results);
        if response.warnings.is_empty() {
            self.cache.lock().unwrap_or_else(|e| e.into_inner()).insert(
                key,
                response.clone(),
                Instant::now(),
            );
        }
        response
    }
    async fn piratebay(&self, q: &str, categories: &str) -> Result<Vec<SearchResult>> {
        let variants = Query::new(q).variants();
        merge(join_all(variants.iter().map(|q| self.piratebay_query(q, categories))).await)
    }
    async fn piratebay_query(&self, q: &str, categories: &str) -> Result<Vec<SearchResult>> {
        let data = self
            .json(
                self.endpoint("piratebay", "https://apibay.org", "/q.php"),
                &[("q", q), ("cat", categories)],
            )
            .await?;
        let items = data
            .as_array()
            .context("Pirate Bay returned an unexpected response")?;
        let mut results = vec![];
        for item in items {
            let name = clean_html(&s(&item["name"]));
            let hash = s(&item["info_hash"]).to_lowercase();
            if s(&item["id"]) == "0" || name == "No results returned" || !valid_hash(&hash) {
                continue;
            }
            let category = match n(&item["category"]) {
                100..200 => "Audio",
                200..300 => "Video",
                300..400 => "Applications",
                400..500 => "Games",
                500..600 => "Porn",
                _ => "Other",
            };
            results.push(SearchResult {
                source: "piratebay".into(),
                magnet: magnet(&hash, &name),
                name,
                hash,
                size: n(&item["size"]),
                seeders: n(&item["seeders"]),
                leechers: n(&item["leechers"]),
                details_url: format!(
                    "https://thepiratebay.org/description.php?id={}",
                    s(&item["id"])
                ),
                category: category.into(),
                ..Default::default()
            });
        }
        Ok(results)
    }
    async fn fitgirl(&self, q: &str) -> Result<Vec<SearchResult>> {
        let query = Query::new(q);
        if query.is_empty() {
            return Ok(vec![]);
        }
        // Posts mention many other games, so search titles before whole posts.
        let variants = query.title_variants();
        let titles = join_all(variants.iter().map(|q| self.fitgirl_posts(q, &query, true)));
        let mut posts = merge(titles.await);
        if posts.as_ref().is_ok_and(Vec::is_empty) {
            posts = self.fitgirl_posts(&variants[0], &query, false).await;
        }
        let mut results = match posts {
            Ok(results) => results,
            Err(rest_error) => {
                let rss = self
                    .text(
                        self.endpoint("fitgirl", "https://fitgirl-repacks.site", "/feed/"),
                        &[("s", q)],
                    )
                    .await
                    .with_context(|| format!("REST and RSS unavailable ({rest_error})"))?;
                if !rss.contains("<rss") && !rss.contains("<feed") {
                    bail!("FitGirl returned an invalid RSS response");
                }
                fitgirl_rss(&rss, &query)
            }
        };
        if self.base.is_none() {
            let swarm = scrape(&results.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()).await;
            for r in &mut results {
                if let Some((seed, leech)) = swarm.get(&r.hash) {
                    r.seeders = *seed;
                    r.leechers = *leech;
                }
            }
        }
        Ok(results)
    }
    async fn fitgirl_posts(
        &self,
        q: &str,
        query: &Query,
        titles_only: bool,
    ) -> Result<Vec<SearchResult>> {
        let mut params = vec![
            ("search", q),
            ("orderby", "relevance"),
            ("per_page", "50"),
            ("_fields", "id,link,title,content,modified"),
        ];
        if titles_only {
            params.push(("search_columns[]", "post_title"));
        }
        let url = self.endpoint(
            "fitgirl",
            "https://fitgirl-repacks.site",
            "/wp-json/wp/v2/posts",
        );
        let data = self.json(url, &params).await?;
        let posts = data.as_array().context("Unexpected REST response")?;
        Ok(posts
            .iter()
            .filter_map(|post| {
                fitgirl_row(
                    &s(&post["title"]["rendered"]),
                    &s(&post["content"]["rendered"]),
                    &s(&post["link"]),
                    query,
                )
            })
            .collect())
    }
    async fn yts(&self, q: &str) -> Result<Vec<SearchResult>> {
        let variants = Query::new(q).title_variants();
        merge(join_all(variants.iter().map(|q| self.yts_query(q))).await)
    }
    async fn yts_query(&self, q: &str) -> Result<Vec<SearchResult>> {
        let mut last_error = unreachable("YTS");
        for base in YTS_MIRRORS {
            match self
                .json(
                    self.endpoint("yts", base, "/api/v2/list_movies.json"),
                    &[
                        ("query_term", q),
                        ("sort_by", "like_count"),
                        ("order_by", "desc"),
                        ("limit", "50"),
                    ],
                )
                .await
            {
                Err(e) if is_unreachable(&e) => {}
                Err(e) => last_error = e,
                Ok(data) => {
                    if data["status"] == "error" {
                        last_error = anyhow::anyhow!(s(&data["status_message"]));
                        continue;
                    }
                    let mut results = vec![];
                    let Some(movies) = data["data"]["movies"].as_array() else {
                        if data["data"]["movie_count"].as_u64() == Some(0) {
                            return Ok(vec![]);
                        }
                        last_error = anyhow::anyhow!("YTS returned an unexpected response");
                        continue;
                    };
                    for movie in movies {
                        // The API host has no movie pages, so prefer the link it returns.
                        let details_url = match movie["url"].as_str() {
                            Some(url) if !url.is_empty() => url.to_owned(),
                            _ => format!("{YTS_SITE}/movies/{}", s(&movie["slug"])),
                        };
                        let Some(torrents) = movie["torrents"].as_array() else {
                            continue;
                        };
                        for t in torrents {
                            let hash = s(&t["hash"]).to_lowercase();
                            if !valid_hash(&hash) {
                                continue;
                            }
                            let name = format!(
                                "{} ({}) [{} {}]",
                                s(&movie["title"]),
                                n(&movie["year"]),
                                s(&t["quality"]),
                                s(&t["type"])
                            );
                            results.push(SearchResult {
                                source: "yts".into(),
                                magnet: magnet(&hash, &name),
                                name,
                                hash,
                                size: n(&t["size_bytes"]),
                                seeders: n(&t["seeds"]),
                                leechers: n(&t["peers"]),
                                details_url: details_url.clone(),
                                category: "Movies".into(),
                                description: clean_html(&s(&movie["summary"])),
                            });
                        }
                    }
                    return Ok(results);
                }
            }
            if self.base.is_some() {
                break;
            }
        }
        Err(last_error)
    }
    async fn tv(&self, q: &str) -> Result<Vec<SearchResult>> {
        let query = Query::new(q);
        let name = query.name();
        let shows = self
            .json(
                self.endpoint("tvmaze", "https://api.tvmaze.com", "/search/shows"),
                &[("q", &name)],
            )
            .await?;
        let shows = shows
            .as_array()
            .context("TVMaze returned an unexpected response")?;
        let ids: Vec<String> = shows
            .iter()
            .filter_map(|show| show["show"]["externals"]["imdb"].as_str())
            .map(|id| id.trim_start_matches("tt").to_owned())
            .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
            .take(5)
            .collect();
        let responses = join_all(ids.iter().map(|id| async move {
            let mut last_error = unreachable("EZTV");
            for base in EZTV_MIRRORS {
                let params = [("imdb_id", id.as_str()), ("limit", "50"), ("page", "1")];
                let request = self.json(self.endpoint("eztv", base, "/api/get-torrents"), &params);
                match tokio::time::timeout(Duration::from_secs(5), request).await {
                    Ok(Ok(mut data)) => {
                        if let Value::Array(torrents) = data["torrents"].take() {
                            return Ok(torrents);
                        }
                        // EZTV omits the list for shows it has no torrents for.
                        if n(&data["torrents_count"]) == 0 && !data["torrents_count"].is_null() {
                            return Ok(vec![]);
                        }
                        last_error = anyhow::anyhow!("EZTV returned an unexpected response");
                    }
                    Ok(Err(e)) if !is_unreachable(&e) => last_error = e,
                    // Timed out or could not connect: keep any more specific error.
                    _ => {}
                }
                if self.base.is_some() {
                    break;
                }
            }
            Err(last_error)
        }))
        .await;
        let mut results = vec![];
        let mut seen = HashSet::new();
        let mut failure = None;
        for response in responses {
            match response {
                Err(e) => failure = Some(e),
                Ok(items) => {
                    for t in items {
                        let hash = s(&t["hash"]).to_lowercase();
                        let name = s(&t["filename"]);
                        if !valid_hash(&hash) || !seen.insert(hash.clone()) || !query.touches(&name)
                        {
                            continue;
                        }
                        let uri = s(&t["magnet_url"]);
                        results.push(SearchResult {
                            source: "tv".into(),
                            magnet: if uri.is_empty() {
                                magnet(&hash, &name)
                            } else {
                                uri
                            },
                            name,
                            hash,
                            size: n(&t["size_bytes"]),
                            seeders: n(&t["seeds"]),
                            leechers: n(&t["peers"]),
                            details_url: s(&t["episode_url"]),
                            category: "TV".into(),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        if results.is_empty()
            && let Some(e) = failure
        {
            return Err(e);
        }
        Ok(results)
    }
}

/// Combine the answers to several wordings of one query. The first is what the user
/// typed, so its failure counts; the others only add results.
fn merge(responses: Vec<Result<Vec<SearchResult>>>) -> Result<Vec<SearchResult>> {
    let mut seen = HashSet::new();
    let mut results = vec![];
    for (i, response) in responses.into_iter().enumerate() {
        match response {
            Ok(rows) => results.extend(rows.into_iter().filter(|r| seen.insert(r.hash.clone()))),
            Err(e) if i == 0 => return Err(e),
            Err(_) => {}
        }
    }
    Ok(results)
}

fn is_unreachable(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<reqwest::Error>()
        .is_some_and(|e| e.is_connect() || e.is_timeout())
}

fn unreachable(provider: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "Could not connect to any {provider} server. They may be down, or your internet \
         provider or DNS may be blocking them"
    )
}

pub fn source_name(source: &str) -> &str {
    match source {
        "piratebay" => "Pirate Bay",
        "fitgirl" => "FitGirl",
        "yts" => "YTS",
        "tv" => "TV Shows",
        _ => "All",
    }
}

async fn scrape(hashes: &[String]) -> HashMap<String, (u64, u64)> {
    if hashes.is_empty() {
        return HashMap::new();
    }
    let valid: Vec<_> = hashes
        .iter()
        .filter(|h| valid_hash(h))
        .take(60)
        .cloned()
        .collect();
    let mut requests = FuturesUnordered::new();
    for endpoint in ["tracker.opentrackr.org:1337", "tracker.torrent.eu.org:451"] {
        requests.push(tokio::time::timeout(
            Duration::from_secs(4),
            scrape_tracker(endpoint, &valid),
        ));
    }
    while let Some(result) = requests.next().await {
        if let Ok(Ok(stats)) = result {
            return stats;
        }
    }
    HashMap::new()
}
async fn scrape_tracker(endpoint: &str, hashes: &[String]) -> Result<HashMap<String, (u64, u64)>> {
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
    let address = tokio::net::lookup_host(endpoint)
        .await?
        .find(|a| a.is_ipv4())
        .context("No IPv4 tracker address")?;
    socket.connect(address).await?;
    let tx: u32 = rand::random();
    let mut packet = 0x0000041727101980u64.to_be_bytes().to_vec();
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(&tx.to_be_bytes());
    socket.send(&packet).await?;
    let mut response = [0u8; 2048];
    let len = socket.recv(&mut response).await?;
    if len < 16 || response[..4] != 0u32.to_be_bytes() || response[4..8] != tx.to_be_bytes() {
        bail!("Invalid tracker handshake");
    }
    let tx: u32 = rand::random();
    let mut packet = response[8..16].to_vec();
    packet.extend_from_slice(&2u32.to_be_bytes());
    packet.extend_from_slice(&tx.to_be_bytes());
    for h in hashes {
        packet.extend_from_slice(&hex::decode(h)?);
    }
    socket.send(&packet).await?;
    let len = socket.recv(&mut response).await?;
    if len < 8 + 12 * hashes.len()
        || response[..4] != 2u32.to_be_bytes()
        || response[4..8] != tx.to_be_bytes()
    {
        bail!("Invalid tracker scrape response");
    }
    Ok(hashes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let offset = 8 + i * 12;
            (
                h.clone(),
                (
                    u32::from_be_bytes(response[offset..offset + 4].try_into().unwrap()) as u64,
                    u32::from_be_bytes(response[offset + 8..offset + 12].try_into().unwrap())
                        as u64,
                ),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    const HASH: &str = "abcdef0123456789abcdef0123456789abcdef01";

    fn client(base: String) -> SearchClient {
        SearchClient {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .no_proxy()
                .build()
                .expect("test client"),
            base: Some(base),
            cache: Default::default(),
        }
    }

    /// Serve each path prefix with a fixed JSON body on a local port.
    async fn serve(routes: Vec<(&'static str, String)>) -> SearchClient {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("local port");
        let address = listener.local_addr().expect("local address");
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = vec![];
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read_exact(&mut byte).await.is_err() {
                        break;
                    }
                    request.push(byte[0]);
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let body = routes
                    .iter()
                    .find(|(path, _)| request.starts_with(&format!("GET {path}")))
                    .map_or("", |(_, body)| body);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        client(format!("http://{address}"))
    }

    #[tokio::test]
    async fn yts_details_link_to_the_site_not_the_api_host() {
        let torrents = |hash: &str| format!(r#"[{{"hash":"{hash}","quality":"720p"}}]"#);
        let (one, two) = (torrents(HASH), torrents(&"b".repeat(40)));
        let body = format!(
            r#"{{"status":"ok","data":{{"movies":[
            {{"title":"Ubuntu One","slug":"one","url":"https://site.example/movies/one","torrents":{one}}},
            {{"title":"Ubuntu Two","slug":"two","torrents":{two}}}]}}}}"#
        );
        let response = serve(vec![("/yts/", body)])
            .await
            .search("Ubuntu", "yts")
            .await;
        assert!(response.warnings.is_empty(), "{:?}", response.warnings);
        let urls: Vec<_> = response.results.iter().map(|r| &r.details_url).collect();
        assert_eq!(
            urls,
            [
                "https://site.example/movies/one",
                "https://yts.pw/movies/two"
            ]
        );
    }

    #[tokio::test]
    async fn tv_show_without_torrents_is_empty_but_other_shapes_fail() {
        let shows = r#"[{"show":{"externals":{"imdb":"tt0000001"}}}]"#;
        for (body, warnings) in [
            (r#"{"imdb_id":"0000001","torrents_count":0}"#, 0),
            (r#"{"torrents_count":3}"#, 1),
            (r#"{"error":"changed"}"#, 1),
        ] {
            let response = serve(vec![("/tvmaze/", shows.into()), ("/eztv/", body.into())])
                .await
                .search("Ubuntu", "tv")
                .await;
            assert!(response.results.is_empty());
            assert_eq!(response.warnings.len(), warnings, "{body}");
        }
    }

    #[tokio::test]
    async fn unreachable_provider_suggests_a_network_block() {
        // Bind then drop, so nothing listens on the port.
        let address = TcpListener::bind("127.0.0.1:0")
            .await
            .and_then(|l| l.local_addr())
            .expect("local port");
        let response = client(format!("http://{address}"))
            .search("Ubuntu", "yts")
            .await;
        assert_eq!(response.warnings.len(), 1);
        assert!(
            response.warnings[0].contains("Could not connect to any YTS server"),
            "{:?}",
            response.warnings
        );
    }

    #[tokio::test]
    async fn tv_falls_back_to_pirate_bay_tv_categories_only_when_eztv_fails() {
        let shows = r#"[{"show":{"externals":{"imdb":"tt0000001"}}}]"#;
        let rows = format!(
            r#"[{{"id":"42","name":"Ubuntu S01","info_hash":"{HASH}","category":"205","seeders":"5"}}]"#
        );
        let routes = |eztv: &str| {
            vec![
                ("/tvmaze/", shows.to_owned()),
                ("/eztv/", eztv.to_owned()),
                ("/piratebay/q.php?q=Ubuntu&cat=205%2C208", rows.clone()),
                ("/piratebay/q.php?q=Ubuntu&cat=0", "[]".to_owned()),
                ("/yts/", r#"{"data":{"movie_count":0}}"#.to_owned()),
            ]
        };

        let broken = serve(routes("not json")).await;
        let response = broken.search("Ubuntu", "tv").await;
        assert_eq!(response.results.len(), 1);
        assert_eq!(response.results[0].source, "piratebay");
        assert_eq!(response.warnings.len(), 1);
        assert!(response.warnings[0].contains("Showing Pirate Bay TV results instead"));
        assert!(broken.search("Ubuntu", "all").await.results.is_empty());

        let working = serve(routes(r#"{"torrents_count":0}"#)).await;
        let response = working.search("Ubuntu", "tv").await;
        assert!(response.results.is_empty() && response.warnings.is_empty());
    }

    #[tokio::test]
    async fn extra_wordings_add_results_and_the_typed_one_reports_failures() {
        let row = |hash: &str, name: &str| {
            format!(r#"{{"id":"1","name":"{name}","info_hash":"{hash}","seeders":"1"}}"#)
        };
        let (one, two) = (row(HASH, "Rocky 2"), row(&"b".repeat(40), "Rocky II"));
        let typed = "/piratebay/q.php?q=rocky+2&";
        let roman = "/piratebay/q.php?q=rocky+ii&";
        let client = serve(vec![
            (typed, format!("[{one}]")),
            (roman, format!("[{one},{two}]")),
        ])
        .await;
        let response = client.search("rocky 2", "piratebay").await;
        assert_eq!(response.results.len(), 2);
        assert!(response.warnings.is_empty());

        let client = serve(vec![(typed, "broken".into()), (roman, format!("[{two}]"))]).await;
        let response = client.search("rocky 2", "piratebay").await;
        assert_eq!(response.warnings.len(), 1);
    }

    #[tokio::test]
    async fn fitgirl_searches_whole_posts_only_when_titles_find_nothing() {
        let post = |name: &str| {
            format!(
                r#"[{{"title":{{"rendered":"{name}"}},"content":{{"rendered":"magnet:?xt=urn:btih:{HASH}"}}}}]"#
            )
        };
        let posts = "/fitgirl/wp-json/wp/v2/posts?search=ubuntu&orderby=relevance&per_page=50&_fields=id%2Clink%2Ctitle%2Ccontent%2Cmodified";
        let titles: &'static str = Box::leak(format!("{posts}&search_columns").into_boxed_str());
        for (found, expected) in [
            (post("Ubuntu One"), "Ubuntu One"),
            ("[]".into(), "Ubuntu Two"),
        ] {
            let client = serve(vec![(titles, found), (posts, post("Ubuntu Two"))]).await;
            let response = client.search("ubuntu", "fitgirl").await;
            assert!(response.warnings.is_empty(), "{:?}", response.warnings);
            assert_eq!(response.results[0].name, expected);
        }
    }
}
