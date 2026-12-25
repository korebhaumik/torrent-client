//! Decides how to word a query for the providers and how well a result answers it.
use crate::model::SearchResult;
use std::{cmp::Reverse, collections::HashSet};

const MAX_VARIANTS: usize = 3;
const MAX_RESULTS: usize = 200;
const ROMAN: [&str; 9] = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];

/// Split into lowercase words without accents. Apostrophes join, as
/// in "Ocean's" and "oceans", except after a single letter, as in "d'Amélie".
fn words(text: &str) -> Vec<String> {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\'' | '’' | '‘' | '`' => {
                if plain
                    .rsplit(' ')
                    .next()
                    .is_some_and(|w| w.chars().count() == 1)
                {
                    plain.push(' ');
                }
            }
            '\u{300}'..='\u{36f}' => {}
            'à'..='å' | 'ā' | 'ă' | 'ą' => plain.push('a'),
            'ç' | 'ć' | 'č' => plain.push('c'),
            'è'..='ë' | 'ē' | 'ę' | 'ě' => plain.push('e'),
            'ì'..='ï' | 'ī' | 'ı' => plain.push('i'),
            'ñ' | 'ń' | 'ň' => plain.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => plain.push('o'),
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => plain.push('u'),
            'ý' | 'ÿ' => plain.push('y'),
            'ś' | 'š' | 'ş' => plain.push('s'),
            'ź' | 'ż' | 'ž' => plain.push('z'),
            'ł' => plain.push('l'),
            'ğ' => plain.push('g'),
            'æ' => plain.push_str("ae"),
            'œ' => plain.push_str("oe"),
            'ß' => plain.push_str("ss"),
            c if c.is_alphanumeric() => plain.push(c),
            _ => plain.push(' '),
        }
    }
    plain.split_whitespace().map(str::to_owned).collect()
}

fn number(word: &str) -> Option<u32> {
    (word.len() <= 2 && word.bytes().all(|b| b.is_ascii_digit()))
        .then(|| word.parse().ok())
        .flatten()
}

/// Read "s01", "s01e02", or "1x02".
fn season_episode(word: &str) -> Option<(u32, Option<u32>)> {
    if let Some(rest) = word.strip_prefix('s') {
        return match rest.split_once('e') {
            Some((season, episode)) => Some((number(season)?, Some(number(episode)?))),
            None => Some((number(rest)?, None)),
        };
    }
    let (season, episode) = word.split_once('x')?;
    (episode.len() == 2).then_some(())?;
    Some((number(season)?, Some(number(episode)?)))
}

/// Give different spellings of the same thing one form, for both queries and names:
/// "Season 1" and "S01", "II" and "2", "4K" and "2160p", "HEVC" and "x265".
fn canonical(text: &str) -> Vec<String> {
    let words = words(text);
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut season = None;
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        let next = words.get(i + 1).map(String::as_str);
        let next_number = next.and_then(number);
        i += 1;
        let found = match (word, next_number) {
            ("season" | "seasons", Some(n)) => {
                i += 1;
                Some((n, None))
            }
            ("episode", Some(n)) => {
                i += 1;
                out.push(format!("e{n:02}"));
                continue;
            }
            _ => season_episode(word),
        };
        // "S01-05", "S01-S05", and "Season 1 2 3" cover every season in between,
        // but the numbers in "S01 5.1" are an audio format.
        let last = match (found, season, number(word)) {
            (Some((n, _)), _, _) => Some(n),
            (None, Some(_), Some(n)) if !matches!(next, Some("0" | "1")) => Some(n),
            _ => None,
        };
        if let Some(last) = last {
            let first = season.filter(|s| *s < last).map_or(last, |s| s + 1);
            out.extend((first..=last).map(|n| format!("s{n:02}")));
            if let Some((_, Some(episode))) = found {
                out.push(format!("e{episode:02}"));
                season = None;
            } else {
                season = Some(last);
            }
            continue;
        }
        season = None;
        out.push(match (word, next) {
            ("h", Some("264" | "265")) => {
                i += 1;
                format!("x{}", words[i - 1])
            }
            ("4k" | "uhd", _) => "2160p".into(),
            ("h265" | "hevc", _) => "x265".into(),
            ("h264" | "avc", _) => "x264".into(),
            ("bdrip" | "brrip", _) => "bluray".into(),
            _ => match ROMAN.iter().position(|r| *r == word) {
                Some(p) => (p + 2).to_string(),
                None => word.to_owned(),
            },
        });
    }
    out
}

fn is_stopword(word: &str) -> bool {
    matches!(word, "the" | "a" | "an" | "and" | "of" | "for" | "to")
}

fn is_quality(word: &str) -> bool {
    matches!(
        word,
        "2160p"
            | "1080p"
            | "720p"
            | "480p"
            | "bluray"
            | "web"
            | "webrip"
            | "remux"
            | "hdr"
            | "x264"
            | "x265"
            | "av1"
            | "10bit"
    )
}

/// Words that describe a release rather than name it.
fn is_qualifier(word: &str) -> bool {
    let year = word.len() == 4 && word.parse().is_ok_and(|y: u32| (1900..2040).contains(&y));
    let numbered = |prefix| {
        word.strip_prefix(prefix)
            .is_some_and(|n: &str| n.len() == 2 && number(n).is_some())
    };
    year || is_quality(word) || numbered('s') || numbered('e')
}

/// The words that carry meaning, in their shared form.
pub fn tokens(text: &str) -> Vec<String> {
    let mut words = canonical(text);
    if words.iter().any(|w| !is_stopword(w)) {
        words.retain(|w| !is_stopword(w));
    }
    words
}

/// Compare whole words so "us" does not match "house"; longer ones may be a prefix
/// or a plural.
fn same_word(wanted: &str, word: &str) -> bool {
    wanted == word
        || (wanted.len() >= 4 && word.starts_with(wanted))
        || (wanted.len() >= 5 && wanted.strip_suffix('s') == Some(word))
}

fn missing(wanted: &[String], name: &[String]) -> usize {
    let pairs = |w: &[String]| w.windows(2).map(|p| p.concat()).collect::<Vec<_>>();
    let name_pairs = pairs(name);
    let has = |w: &String| {
        name.iter().any(|n| same_word(w, n))
            // "spiderman" finds "Spider-Man".
            || (w.len() >= 5 && name_pairs.contains(w))
    };
    // "spider man" finds "Spiderman".
    let joined = |i: usize| {
        wanted
            .get(i..i + 2)
            .is_some_and(|p| p[0].len() + p[1].len() >= 5 && name.contains(&p.concat()))
    };
    (0..wanted.len())
        .filter(|&i| !has(&wanted[i]) && !joined(i) && !(i > 0 && joined(i - 1)))
        .count()
}

/// Where `title` appears as consecutive words, ignoring how they are spaced.
fn phrase(title: &str, name: &[String]) -> Option<(usize, usize)> {
    (0..name.len()).find_map(|start| {
        let mut rest = title;
        for (i, word) in name.iter().enumerate().skip(start) {
            rest = rest.strip_prefix(word.as_str())?;
            if rest.is_empty() {
                return Some((start, i + 1));
            }
        }
        None
    })
}

pub(super) struct Query {
    text: String,
    title: Vec<String>,
    qualifiers: Vec<String>,
}

impl Query {
    pub(super) fn new(text: &str) -> Self {
        let (qualifiers, title): (Vec<_>, Vec<_>) =
            tokens(text).into_iter().partition(|w| is_qualifier(w));
        // Some titles are only a year or a similar word, such as "1917".
        let (title, qualifiers) = if title.is_empty() {
            (qualifiers, vec![])
        } else {
            (title, qualifiers)
        };
        Self {
            text: text.to_owned(),
            title,
            qualifiers,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.title.is_empty()
    }

    fn is_imdb_id(&self) -> bool {
        self.text
            .strip_prefix("tt")
            .is_some_and(|id| id.len() >= 7 && id.bytes().all(|b| b.is_ascii_digit()))
    }

    /// A cheap first check: does the name share any title word?
    pub(super) fn touches(&self, name: &str) -> bool {
        missing(&self.title, &tokens(name)) < self.title.len()
    }

    /// Wordings to send: as typed, in plain words, and with numerals, seasons, and 4K
    /// written the other way, because providers match names literally.
    pub(super) fn variants(&self) -> Vec<String> {
        self.wordings(words(&self.text), &self.text)
    }

    /// As [`Self::variants`], for providers whose titles exclude the video quality.
    pub(super) fn title_variants(&self) -> Vec<String> {
        let all = words(&self.text);
        let quality = |w: &String| canonical(w).iter().all(|c| is_quality(c));
        if all.iter().all(quality) || !all.iter().any(quality) {
            return self.variants();
        }
        let kept: Vec<_> = all.into_iter().filter(|w| !quality(w)).collect();
        let text = kept.join(" ");
        self.wordings(kept, &text)
    }

    /// The name alone, for looking up a show without its season, year, or quality.
    pub(super) fn name(&self) -> String {
        let all = words(&self.text);
        let mut kept = vec![];
        let mut i = 0;
        while i < all.len() {
            let numbered = matches!(all[i].as_str(), "season" | "episode")
                && all.get(i + 1).is_some_and(|w| number(w).is_some());
            if numbered {
                i += 2;
                continue;
            }
            if !canonical(&all[i]).iter().all(|w| is_qualifier(w)) {
                kept.push(all[i].as_str());
            }
            i += 1;
        }
        if kept.is_empty() {
            self.text.clone()
        } else {
            kept.join(" ")
        }
    }

    fn wordings(&self, plain: Vec<String>, typed: &str) -> Vec<String> {
        let mut other: Vec<String> = vec![];
        let mut i = 0;
        while i < plain.len() {
            let word = plain[i].as_str();
            let next = plain.get(i + 1).and_then(|w| number(w));
            i += 1;
            if let ("season" | "episode", Some(n)) = (word, next) {
                i += 1;
                let code = format!("{}{n:02}", &word[..1]);
                match other.last_mut() {
                    // Names write "S01E02" as one word.
                    Some(last) if word == "episode" && season_episode(last).is_some() => {
                        last.push_str(&code)
                    }
                    _ => other.push(code),
                }
            } else if let Some((season, None)) = season_episode(word) {
                other.push(format!("season {season}"));
            } else if word == "4k" {
                other.push("2160p".into());
            } else if let Some(p) = ROMAN.iter().position(|r| *r == word) {
                other.push((p + 2).to_string());
            } else {
                let roman = number(word)
                    .and_then(|n| ROMAN.get((n as usize).checked_sub(2)?))
                    .filter(|_| i > 1);
                other.push(roman.map_or(word, |r| *r).to_owned());
            }
        }
        let typed = typed.replace(['\'', '’', '‘', '`'], " ");
        let mut seen = HashSet::new();
        [typed, plain.join(" "), other.join(" ")]
            .into_iter()
            .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|v| !v.is_empty() && seen.insert(v.to_lowercase()))
            .take(MAX_VARIANTS)
            .collect()
    }

    /// Order by how well names answer the query, weighed against seeders. Partial
    /// matches are kept only when nothing matches completely.
    pub(super) fn rank(&self, mut results: Vec<SearchResult>) -> Vec<SearchResult> {
        if self.is_imdb_id() {
            // Providers resolve these IDs; names do not contain them.
            results.sort_by_key(|row| Reverse(row.seeders));
            return results;
        }
        let title = self.title.concat();
        let mut rows: Vec<_> = results
            .into_iter()
            .filter_map(|row| {
                let name = tokens(&row.name);
                let absent = missing(&self.title, &name);
                if absent * 2 > self.title.len() || absent == self.title.len() {
                    return None;
                }
                let place = match phrase(&title, &name) {
                    // The whole title, not the start of a longer one.
                    Some((0, end)) if name.get(end).is_none_or(|w| ends_title(w)) => 8,
                    Some((0, _)) => 4,
                    Some(_) => 2,
                    None => 0,
                };
                let score = place + (row.seeders.saturating_add(1)).ilog2();
                Some((absent, missing(&self.qualifiers, &name), score, row))
            })
            .collect();
        if rows.iter().any(|(title, other, ..)| title + other == 0) {
            rows.retain(|(title, other, ..)| title + other == 0);
        }
        rows.sort_by_key(|(title, other, score, row)| {
            (*title, *other, Reverse(*score), Reverse(row.seeders))
        });
        let mut seen = HashSet::new();
        rows.into_iter()
            .map(|(.., row)| row)
            .filter(|row| seen.insert(row.hash.clone()))
            .take(MAX_RESULTS)
            .collect()
    }
}

fn ends_title(word: &str) -> bool {
    is_qualifier(word)
        || word
            .strip_prefix('v')
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranked(query: &str, names: &[(&str, u64)]) -> Vec<String> {
        let rows = names
            .iter()
            .enumerate()
            .map(|(i, (name, seeders))| SearchResult {
                name: (*name).into(),
                hash: format!("{i:040}"),
                seeders: *seeders,
                ..Default::default()
            })
            .collect();
        Query::new(query)
            .rank(rows)
            .into_iter()
            .map(|r| r.name)
            .collect()
    }

    #[test]
    fn words_match_whole_so_popular_lookalikes_are_dropped() {
        let names = [
            ("Warhammer: House of Dust", 900),
            ("Outbreak: Shades of Horror", 800),
            ("The Last of Us: Part I", 5),
            ("Hades – v1.3", 60),
            ("Hades II – v1.1", 10),
        ];
        assert_eq!(ranked("the last of us", &names), ["The Last of Us: Part I"]);
        assert_eq!(ranked("hades 2", &names), ["Hades II – v1.1"]);
        assert_eq!(ranked("hades", &names), ["Hades – v1.3", "Hades II – v1.1"]);
    }

    #[test]
    fn exact_titles_beat_longer_ones_unless_nearly_dead() {
        let names = [
            ("The General's Daughter (1999)", 40),
            ("The General (1926) [720p]", 7),
            ("The General Line (1929)", 30),
        ];
        assert_eq!(
            ranked("the general", &names),
            [
                "The General (1926) [720p]",
                "The General Line (1929)",
                "The General's Daughter (1999)"
            ]
        );
        let names = [("Metropolis 1927", 0), ("Metropolis Restored 1927", 900)];
        assert_eq!(ranked("metropolis", &names)[0], "Metropolis Restored 1927");
    }

    #[test]
    fn spellings_of_the_same_title_match() {
        for (query, name) in [
            ("oceans eleven", "Ocean’s Eleven (1960)"),
            ("ocean's eleven", "Oceans.Eleven.1960"),
            ("spiderman", "Spider-Man (2002)"),
            ("spider man", "Spiderman 2002"),
            ("amelie", "Le fabuleux destin d'Amélie Poulain"),
            ("rocky 2 4k", "Rocky II 2160p"),
            ("show s02e03", "Show 2x03 HEVC"),
            ("show season 3", "Show Season 1-5"),
            ("show season 3", "Show S01-S05"),
            ("show season 3 x265", "Show Season 1 2 3 H.265"),
            ("метрополис", "Метрополис 1927"),
            ("1917", "1917 (2019)"),
            ("it", "It (2017)"),
        ] {
            let query = Query::new(query);
            let name = tokens(name);
            assert_eq!(missing(&query.title, &name), 0, "{name:?}");
            assert_eq!(missing(&query.qualifiers, &name), 0, "{name:?}");
        }
        // "5.1" is audio, not a range of seasons.
        assert!(!tokens("Show S01 5.1 x264").contains(&"s03".to_owned()));
    }

    #[test]
    fn partial_matches_are_a_fallback() {
        let names = [("Show S01 720p", 9), ("Show S02 1080p", 3), ("Other", 99)];
        assert_eq!(ranked("show s02", &names), ["Show S02 1080p"]);
        assert_eq!(
            ranked("show 2160p", &names),
            ["Show S01 720p", "Show S02 1080p"]
        );
        assert!(ranked("missing title", &names).is_empty());
    }

    #[test]
    fn variants_cover_provider_spellings_without_repeats() {
        let all = |q: &str| Query::new(q).variants();
        assert_eq!(all("ubuntu"), ["ubuntu"]);
        assert_eq!(all("Ocean's Eleven"), ["Ocean s Eleven", "oceans eleven"]);
        assert_eq!(all("rocky 2"), ["rocky 2", "rocky ii"]);
        assert_eq!(all("Rocky II"), ["Rocky II", "rocky 2"]);
        assert_eq!(all("show season 1"), ["show season 1", "show s01"]);
        assert_eq!(all("show season 1 episode 2")[1], "show s01e02");
        assert_eq!(all("show s01"), ["show s01", "show season 1"]);
        assert_eq!(
            Query::new("blade runner 2049 1080p").title_variants(),
            ["blade runner 2049"]
        );
        assert_eq!(Query::new("4k").title_variants()[0], "4k");
        for (query, name) in [
            ("The Show season 1 episode 2", "the show"),
            ("The Show 1959 S01E02 1080p", "the show"),
            ("1923", "1923"),
        ] {
            assert_eq!(Query::new(query).name(), name);
        }
    }
}
