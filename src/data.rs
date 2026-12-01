//! Keeps the LFG+ data add-ons the player installed up to date. Each one is a folder named
//! `LFGPlus_Data_<Version>_<Region>` in a game's `Interface/AddOns`; lfg.plus rebuilds them every night and serves
//! the latest as a zip. About once a day the helper asks for the latest of each one it finds, and when it changed,
//! replaces the folder with the new one. It never adds a data add-on the player didn't install. When it asks drifts by
//! up to a few hours from day to day, so helpers don't all ask at the same moment.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::wow;

/// Where the data add-ons are served.
pub const DATA_SITE: &str = "https://data.lfg.plus";
/// How often to look for new data: a day apart, give or take up to three hours.
pub const CHECK_EVERY: u64 = 24 * 60 * 60;
pub const CHECK_SPREAD: u64 = 3 * 60 * 60;
/// How soon to look again after something went wrong: an hour, give or take a quarter of one.
pub const RETRY_EVERY: u64 = 60 * 60;
pub const RETRY_SPREAD: u64 = 15 * 60;
/// When a look is due as the helper starts, it comes within this long, so computers started together don't ask
/// together.
pub const START_SPREAD: u64 = 15 * 60;

/// `base`, give or take up to `spread`, chosen by `roll`.
fn around(base: u64, spread: u64, roll: u64) -> u64 {
    base - spread + roll % (spread * 2 + 1)
}

/// When to look next after a look at `at` that went well (`ok`) or not. `roll` is any random number.
pub fn next_check(at: u64, ok: bool, roll: u64) -> u64 {
    if ok { at + around(CHECK_EVERY, CHECK_SPREAD, roll) } else { at + around(RETRY_EVERY, RETRY_SPREAD, roll) }
}

/// When to look first, starting at `now`: a day or so after the last good look (`last`), or, if that's past or there
/// was none, at a moment within the first minutes.
pub fn first_check(now: u64, last: Option<u64>, roll: u64) -> u64 {
    let soon = now + roll % (START_SPREAD + 1);
    last.map_or(soon, |last| next_check(last, true, roll).max(soon))
}

/// A random number: the standard library's random hash keys, mixed with the clock.
pub fn roll() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    hasher.finish()
}

/// The largest zip it downloads, files it unpacks and bytes they come to. A data add-on is far smaller.
const MAX_ZIP: u64 = 64 << 20;
const MAX_FILES: usize = 5000;
const MAX_UNPACKED: u64 = 256 << 20;

const PREFIX: &str = "LFGPlus_Data_";
const VERSIONS: [(&str, &str); 4] =
    [("Retail", "retail"), ("Classic", "classic"), ("ClassicEra", "classic-era"), ("Forever", "forever")];
const REGIONS: [(&str, &str); 4] = [("US", "us"), ("EU", "eu"), ("KR", "kr"), ("TW", "tw")];

/// Where a data add-on's latest zip is, from its folder's name (`LFGPlus_Data_Forever_US`); None for any other name.
pub fn url(site: &str, folder: &str) -> Option<String> {
    let (version, region) = folder.strip_prefix(PREFIX)?.rsplit_once('_')?;
    let version = VERSIONS.iter().find(|(name, _)| *name == version)?.1;
    let region = REGIONS.iter().find(|(name, _)| *name == region)?.1;
    Some(format!("{}/addon-data/{version}/{region}/latest.zip", site.trim_end_matches('/')))
}

/// Every data add-on folder installed in the game folders of `roots`.
pub fn installed(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for game_dir in roots.iter().flat_map(|r| wow::game_dirs(r)) {
        let Ok(entries) = fs::read_dir(game_dir.join("Interface").join("AddOns")) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let named = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| url("", n).is_some());
            if named && path.is_dir() {
                found.push(path);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// What the site said about a data add-on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The same as the copy with this tag.
    Same,
    /// A new zip, and its tag.
    New { tag: Option<String>, zip: Vec<u8> },
    /// The site has none for this version and region.
    Missing,
}

/// Asks for a data add-on's latest zip. `tag` is the one the installed copy came with, if every copy did.
pub trait Fetch {
    fn fetch(&mut self, url: &str, tag: Option<&str>) -> Result<Fetched, String>;
}

pub struct HttpFetch {
    http: ureq::Agent,
    user_agent: String,
}

impl HttpFetch {
    pub fn new() -> Self {
        let http = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        HttpFetch { http, user_agent: crate::user_agent() }
    }
}

impl Default for HttpFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for HttpFetch {
    fn fetch(&mut self, url: &str, tag: Option<&str>) -> Result<Fetched, String> {
        let mut request = self.http.get(url).header("User-Agent", &self.user_agent);
        if let Some(tag) = tag {
            request = request.header("If-None-Match", tag);
        }
        let mut response = request.call().map_err(|_| "couldn't reach the site".to_string())?;
        match response.status().as_u16() {
            200 => {
                let tag = response.headers().get("etag").and_then(|t| t.to_str().ok()).and_then(clean_tag);
                let zip = response
                    .body_mut()
                    .with_config()
                    .limit(MAX_ZIP)
                    .read_to_vec()
                    .map_err(|_| "the download broke off or was too large".to_string())?;
                Ok(Fetched::New { tag, zip })
            }
            304 => Ok(Fetched::Same),
            404 => Ok(Fetched::Missing),
            status => Err(format!("the site answered {status}")),
        }
    }
}

/// A tag fit to keep in the state file: printable, with no tabs.
fn clean_tag(tag: &str) -> Option<String> {
    (!tag.is_empty() && tag.len() <= 200 && tag.chars().all(|c| c.is_ascii_graphic() || c == ' '))
        .then(|| tag.to_owned())
}

/// The files of a data add-on's zip, checked: one top-level folder named `folder`, holding plain files only (no
/// folders inside it), among them `<folder>.toc`. Anything else is refused, so nothing is written outside it.
pub fn unpack(zip: &[u8], folder: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|_| "not a zip".to_string())?;
    if archive.len() > MAX_FILES {
        return Err("too many files".into());
    }
    let mut files = Vec::new();
    let mut total = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| "a damaged zip".to_string())?;
        let name = entry.name().map_err(|_| "a damaged zip".to_string())?.into_owned();
        let Some(file) = name.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) else {
            return Err(format!("a file outside {folder}"));
        };
        if file.is_empty() && entry.is_dir() {
            continue;
        }
        if !is_plain_name(file) || entry.is_dir() || entry.encrypted() {
            return Err(format!("an unexpected file in {folder}"));
        }
        let mut bytes = Vec::new();
        let room = MAX_UNPACKED - total;
        (&mut entry).take(room + 1).read_to_end(&mut bytes).map_err(|_| "a damaged zip".to_string())?;
        total += bytes.len() as u64;
        if total > MAX_UNPACKED {
            return Err("too large unpacked".into());
        }
        files.push((file.to_owned(), bytes));
    }
    let toc = format!("{folder}.toc");
    if !files.iter().any(|(name, _)| *name == toc) {
        return Err(format!("no {toc}"));
    }
    Ok(files)
}

/// A file name with nothing that could reach another folder: letters, digits, `_`, `-` and `.`, not starting with `.`.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// The day a data add-on was built, from its TOC's `## Version:` line.
pub fn day(files: &[(String, Vec<u8>)], folder: &str) -> Option<String> {
    let toc = format!("{folder}.toc");
    let (_, bytes) = files.iter().find(|(name, _)| *name == toc)?;
    let text = std::str::from_utf8(bytes).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("## Version:"))?;
    Some(line.trim().to_owned()).filter(|d| !d.is_empty())
}

/// Replaces the folder at `dir` with `files`. The new copy is written beside it first and swapped in, so a failure
/// leaves the old one whole.
pub fn install(dir: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    let name = dir.file_name().and_then(|n| n.to_str()).ok_or_else(|| io::Error::other("no folder name"))?;
    let fresh = dir.with_file_name(format!("{name}.new"));
    let old = dir.with_file_name(format!("{name}.old"));
    for leftover in [&fresh, &old] {
        if leftover.exists() {
            fs::remove_dir_all(leftover)?;
        }
    }
    fs::create_dir(&fresh)?;
    for (file, bytes) in files {
        fs::write(fresh.join(file), bytes)?;
    }
    let had_old = dir.exists();
    if had_old {
        fs::rename(dir, &old)?;
    }
    if let Err(e) = fs::rename(&fresh, dir) {
        if had_old {
            let _ = fs::rename(&old, dir);
        }
        return Err(e);
    }
    if had_old {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(())
}

/// One look at every data add-on installed under `roots`: asks `site` for each version and region once, and replaces
/// every copy that changed. `tags` holds the tag each copy came with, by folder, and is kept to the copies found.
/// Returns true when nothing went wrong.
pub fn refresh(
    site: &str,
    roots: &[PathBuf],
    tags: &mut BTreeMap<PathBuf, String>,
    fetch: &mut impl Fetch,
    journal: &mut Vec<String>,
) -> bool {
    let found = installed(roots);
    tags.retain(|dir, _| found.contains(dir));
    let mut by_url: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for dir in found {
        if let Some(url) = dir.file_name().and_then(|n| n.to_str()).and_then(|n| url(site, n)) {
            by_url.entry(url).or_default().push(dir);
        }
    }
    let mut ok = true;
    for (url, dirs) in by_url {
        let first = tags.get(&dirs[0]).cloned();
        let shared = first.filter(|tag| dirs.iter().all(|d| tags.get(d) == Some(tag)));
        let folder = dirs[0].file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        match fetch.fetch(&url, shared.as_deref()) {
            Ok(Fetched::Same) => {}
            Ok(Fetched::Missing) => journal.push(format!("lfg.plus has no {folder} to download")),
            Ok(Fetched::New { tag, zip }) => {
                let files = match unpack(&zip, &folder) {
                    Ok(files) => files,
                    Err(e) => {
                        journal.push(format!("refused the {folder} download: {e}"));
                        ok = false;
                        continue;
                    }
                };
                let built = day(&files, &folder).map(|d| format!(" from {d}")).unwrap_or_default();
                for dir in dirs {
                    if tag.is_some() && tags.get(&dir) == tag.as_ref() {
                        continue;
                    }
                    match install(&dir, &files) {
                        Ok(()) => {
                            journal.push(format!("updated {}{built}", dir.display()));
                            match &tag {
                                Some(tag) => tags.insert(dir, tag.clone()),
                                None => tags.remove(&dir),
                            };
                        }
                        Err(e) => {
                            journal.push(format!("couldn't update {}: {e}", dir.display()));
                            ok = false;
                        }
                    }
                }
            }
            Err(e) => {
                journal.push(format!("couldn't check for new {folder}: {e}"));
                ok = false;
            }
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_each_data_addon_is_served() {
        let at = |folder| url("https://data.example/", folder);
        assert_eq!(
            at("LFGPlus_Data_Forever_US").as_deref(),
            Some("https://data.example/addon-data/forever/us/latest.zip")
        );
        assert_eq!(
            at("LFGPlus_Data_ClassicEra_TW").as_deref(),
            Some("https://data.example/addon-data/classic-era/tw/latest.zip")
        );
        assert_eq!(
            at("LFGPlus_Data_Retail_EU").as_deref(),
            Some("https://data.example/addon-data/retail/eu/latest.zip")
        );
        assert_eq!(
            at("LFGPlus_Data_Classic_KR").as_deref(),
            Some("https://data.example/addon-data/classic/kr/latest.zip")
        );
        for other in [
            "LFGPlus",
            "LFGPlus_Helper",
            "LFGPlus_Data_Forever_CN",
            "LFGPlus_Data_Mists_US",
            "LFGPlus_Data_Forever_US.new",
            "LFGPlus_Data_Forever",
            "lfgplus_data_forever_us",
        ] {
            assert_eq!(at(other), None, "{other}");
        }
    }

    #[test]
    fn looks_about_once_a_day_and_not_all_at_once() {
        let day = 1_800_000_000;
        assert_eq!(next_check(day, true, 0), day + CHECK_EVERY - CHECK_SPREAD);
        assert_eq!(next_check(day, true, CHECK_SPREAD * 2), day + CHECK_EVERY + CHECK_SPREAD);
        assert_eq!(next_check(day, false, 0), day + RETRY_EVERY - RETRY_SPREAD);
        assert_eq!(next_check(day, false, RETRY_SPREAD * 2), day + RETRY_EVERY + RETRY_SPREAD);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..200 {
            let next = next_check(day, true, roll());
            assert!((day + CHECK_EVERY - CHECK_SPREAD..=day + CHECK_EVERY + CHECK_SPREAD).contains(&next));
            seen.insert(next);
        }
        assert!(seen.len() > 150, "spread out, not the same moment every time");
    }

    #[test]
    fn starts_where_the_last_day_left_off() {
        let now = 1_800_000_000;
        assert_eq!(first_check(now, None, 0), now, "never looked: soon");
        assert_eq!(first_check(now, None, START_SPREAD), now + START_SPREAD);
        assert_eq!(first_check(now, Some(now - 2 * 60 * 60), 0), now - 2 * 60 * 60 + CHECK_EVERY - CHECK_SPREAD);
        assert_eq!(first_check(now, Some(now - 30 * 60 * 60), 60), now + 60, "overdue: soon");
        assert!((now..=now + START_SPREAD).contains(&first_check(now, Some(0), roll())));
    }

    #[test]
    fn keeps_only_tags_that_can_be_written_back() {
        assert_eq!(clean_tag("\"ebbea4dd71d8913b\"").as_deref(), Some("\"ebbea4dd71d8913b\""));
        assert_eq!(clean_tag("W/\"a b\"").as_deref(), Some("W/\"a b\""));
        assert_eq!(clean_tag(""), None);
        assert_eq!(clean_tag("a\tb"), None);
        assert_eq!(clean_tag("a\nb"), None);
        assert_eq!(clean_tag(&"x".repeat(201)), None);
    }

    #[test]
    fn allows_only_plain_file_names() {
        for good in ["Data_0000.lua", "LFGPlus_Data_Forever_US.toc", "a-b.lua"] {
            assert!(is_plain_name(good), "{good}");
        }
        for bad in ["", ".hidden", "..", "../x.lua", "a/b.lua", "a\\b.lua", "C:x.lua", "dät.lua"] {
            assert!(!is_plain_name(bad), "{bad}");
        }
    }

    #[test]
    fn reads_the_day_from_the_toc() {
        let files = |toc: &str| vec![("F.toc".to_string(), toc.as_bytes().to_vec())];
        assert_eq!(day(&files("## Title: x\n## Version: 2026-11-30\nData.lua\n"), "F").as_deref(), Some("2026-11-30"));
        assert_eq!(day(&files("## Version:\n"), "F"), None);
        assert_eq!(day(&files("## Title: x\n"), "F"), None);
        assert_eq!(day(&[("F.toc".into(), vec![0xff])], "F"), None);
        assert_eq!(day(&[], "F"), None);
    }
}
