//! Keeping installed data add-ons current: on fake World of Warcraft folders with a scripted site, and the download
//! itself against a small local server.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use common::serve_bytes;
use lfgplus_helper::data::{self, Fetch, Fetched, HttpFetch};
use lfgplus_helper::engine::Engine;
use lfgplus_helper::upload::{UploadError, Uploader};
use zip::write::SimpleFileOptions;

const SITE: &str = "https://data.example";
const FOREVER_US: &str = "https://data.example/addon-data/forever/us/latest.zip";
const FOREVER_EU: &str = "https://data.example/addon-data/forever/eu/latest.zip";
const RETAIL_EU: &str = "https://data.example/addon-data/retail/eu/latest.zip";

/// A zip of `files` (path inside the zip, text), deflated as the site's are.
fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        if let Some(dir) = name.strip_suffix('/') {
            zip.add_directory(dir, options).expect("folder");
        } else {
            zip.start_file(*name, options).expect("start");
            zip.write_all(text.as_bytes()).expect("write");
        }
    }
    zip.finish().expect("finish").into_inner()
}

/// A data add-on as the site builds it, from `day`.
fn data_zip(folder: &str, day: &str) -> Vec<u8> {
    let toc = format!("## Title: LFG+ Data\n## Version: {day}\nData_0000.lua\n");
    zip_of(&[
        (&format!("{folder}/"), ""),
        (&format!("{folder}/{folder}.toc"), &toc),
        (&format!("{folder}/Data_0000.lua"), day),
    ])
}

/// An installed data add-on, holding an old file that the new copy doesn't have.
fn install_old(game: &Path, folder: &str) -> PathBuf {
    let dir = game.join("Interface").join("AddOns").join(folder);
    fs::create_dir_all(&dir).expect("addon folder");
    fs::write(dir.join(format!("{folder}.toc")), "## Version: 2026-11-01\n").expect("toc");
    fs::write(dir.join("Data_0001.lua"), "old").expect("old file");
    dir
}

/// A World of Warcraft folder with WoW Forever (US data and EU data), Retail (EU data) and Classic (no data), plus
/// LFG+ itself, which is never touched.
fn world() -> (tempfile::TempDir, Vec<PathBuf>) {
    let root = tempfile::tempdir().expect("temp dir");
    let forever = root.path().join("_forever_");
    let installed = vec![
        install_old(&forever, "LFGPlus_Data_Forever_EU"),
        install_old(&forever, "LFGPlus_Data_Forever_US"),
        install_old(&root.path().join("_retail_"), "LFGPlus_Data_Retail_EU"),
    ];
    fs::create_dir_all(root.path().join("_classic_").join("Interface").join("AddOns").join("LFGPlus"))
        .expect("classic");
    fs::create_dir_all(forever.join("Interface").join("AddOns").join("LFGPlus")).expect("lfg+");
    fs::write(forever.join("Interface").join("AddOns").join("LFGPlus_Data_Forever_KR"), "a file, not a folder")
        .expect("file");
    (root, installed)
}

/// Answers from a script, by address, and remembers what it was asked.
#[derive(Default)]
struct Site {
    answers: HashMap<String, Result<Fetched, String>>,
    asked: Vec<(String, Option<String>)>,
}

impl Site {
    fn answer(mut self, url: &str, answer: Result<Fetched, String>) -> Self {
        self.answers.insert(url.to_string(), answer);
        self
    }
}

impl Fetch for Site {
    fn fetch(&mut self, url: &str, tag: Option<&str>) -> Result<Fetched, String> {
        self.asked.push((url.to_string(), tag.map(str::to_string)));
        self.answers.get(url).cloned().unwrap_or(Ok(Fetched::Same))
    }
}

fn new(folder: &str, day: &str, tag: &str) -> Result<Fetched, String> {
    Ok(Fetched::New { tag: Some(tag.to_string()), zip: data_zip(folder, day) })
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).expect("folder").map(|e| e.expect("entry").file_name().to_string_lossy().into()).collect();
    names.sort();
    names
}

#[test]
fn updates_each_installed_data_addon_from_its_own_version_and_region() {
    let (root, installed) = world();
    let mut site = Site::default()
        .answer(FOREVER_US, new("LFGPlus_Data_Forever_US", "2026-11-30", "\"us1\""))
        .answer(FOREVER_EU, new("LFGPlus_Data_Forever_EU", "2026-11-30", "\"eu1\""))
        .answer(RETAIL_EU, new("LFGPlus_Data_Retail_EU", "2026-11-29", "\"re1\""));
    let (mut tags, mut journal) = (BTreeMap::new(), Vec::new());
    assert!(data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));

    let mut asked = site.asked.clone();
    asked.sort();
    assert_eq!(
        asked,
        vec![(FOREVER_EU.to_string(), None), (FOREVER_US.to_string(), None), (RETAIL_EU.to_string(), None)],
        "only the data add-ons installed, each once, and nothing for Classic"
    );
    for dir in &installed {
        let folder = dir.file_name().expect("name").to_string_lossy().into_owned();
        assert_eq!(files_in(dir), vec!["Data_0000.lua".to_string(), format!("{folder}.toc")], "the old file is gone");
        assert!(!dir.with_file_name(format!("{folder}.new")).exists());
        assert!(!dir.with_file_name(format!("{folder}.old")).exists());
    }
    assert_eq!(fs::read_to_string(installed[1].join("Data_0000.lua")).expect("data"), "2026-11-30");
    assert_eq!(fs::read_to_string(installed[2].join("Data_0000.lua")).expect("data"), "2026-11-29");
    assert_eq!(tags.get(&installed[1]).map(String::as_str), Some("\"us1\""));
    assert_eq!(tags.len(), 3);
    assert!(
        journal.iter().any(|l| l.starts_with("updated ") && l.ends_with("LFGPlus_Data_Forever_US from 2026-11-30"))
    );
    let addons = root.path().join("_forever_").join("Interface").join("AddOns");
    assert!(addons.join("LFGPlus").is_dir());
    assert!(addons.join("LFGPlus_Data_Forever_KR").is_file());

    // Next day: it asks with the tag it has, and the site says nothing changed.
    let mut site = Site::default();
    journal.clear();
    assert!(data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
    assert!(site.asked.contains(&(FOREVER_US.to_string(), Some("\"us1\"".to_string()))));
    assert!(journal.is_empty());
    assert_eq!(fs::read_to_string(installed[1].join("Data_0000.lua")).expect("data"), "2026-11-30");
}

#[test]
fn brings_every_copy_of_one_region_up_to_date() {
    let (a, b) = (tempfile::tempdir().expect("a"), tempfile::tempdir().expect("b"));
    let (copy_a, copy_b) = (
        install_old(&a.path().join("_forever_"), "LFGPlus_Data_Forever_US"),
        install_old(&b.path().join("_forever_"), "LFGPlus_Data_Forever_US"),
    );
    let roots = vec![a.path().to_path_buf(), b.path().to_path_buf()];
    let mut tags = BTreeMap::from([(copy_a.clone(), "\"us2\"".to_string())]);
    let mut site = Site::default().answer(FOREVER_US, new("LFGPlus_Data_Forever_US", "2026-11-30", "\"us2\""));
    let mut journal = Vec::new();
    assert!(data::refresh(SITE, &roots, &mut tags, &mut site, &mut journal));
    assert_eq!(site.asked, vec![(FOREVER_US.to_string(), None)], "one copy has no tag, so it asks for the whole zip");
    assert!(copy_a.join("Data_0001.lua").exists(), "the copy that was current is left alone");
    assert!(!copy_b.join("Data_0001.lua").exists());
    assert_eq!(tags.get(&copy_b).map(String::as_str), Some("\"us2\""));
}

#[test]
fn refuses_a_zip_that_isnt_that_data_addon() {
    const US: &str = "LFGPlus_Data_Forever_US";
    let toc = format!("{US}/{US}.toc");
    for (zip, why) in [
        (b"not a zip".to_vec(), "not a zip"),
        (data_zip("LFGPlus_Data_Forever_EU", "2026-11-30"), "a file outside"),
        (zip_of(&[(&toc, ""), ("evil.lua", "")]), "a file outside"),
        (zip_of(&[(&toc, ""), (&format!("{US}/../evil.lua"), "")]), "an unexpected file"),
        (zip_of(&[(&toc, ""), (&format!("{US}/sub/x.lua"), "")]), "an unexpected file"),
        (zip_of(&[(&toc, ""), (&format!("{US}/sub/"), "")]), "an unexpected file"),
        (zip_of(&[(&toc, ""), (&format!("{US}/.hidden"), "")]), "an unexpected file"),
        (zip_of(&[(&format!("{US}/Data_0000.lua"), "")]), "no LFGPlus_Data_Forever_US.toc"),
    ] {
        let (root, installed) = world();
        let mut site = Site::default().answer(FOREVER_US, Ok(Fetched::New { tag: Some("\"x\"".into()), zip }));
        let (mut tags, mut journal) = (BTreeMap::new(), Vec::new());
        assert!(!data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal), "{why}");
        assert!(installed[1].join("Data_0001.lua").exists(), "{why}: the installed copy is untouched");
        assert!(!tags.contains_key(&installed[1]));
        assert!(journal.iter().any(|l| l.contains(&format!("refused the {US} download: {why}"))), "{journal:?}");
    }
}

#[test]
fn reports_what_went_wrong_and_keeps_what_it_has() {
    let (root, installed) = world();
    let mut site = Site::default()
        .answer(FOREVER_US, Ok(Fetched::Missing))
        .answer(FOREVER_EU, Err("couldn't reach the site".into()));
    let (mut tags, mut journal) = (BTreeMap::new(), Vec::new());
    assert!(!data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
    assert!(journal.contains(&"lfg.plus has no LFGPlus_Data_Forever_US to download".to_string()));
    assert!(journal.contains(&"couldn't check for new LFGPlus_Data_Forever_EU: couldn't reach the site".to_string()));
    assert!(installed.iter().all(|dir| dir.join("Data_0001.lua").exists()));

    // A missing download alone isn't a failure: there's nothing to retry.
    let mut site = Site::default().answer(FOREVER_US, Ok(Fetched::Missing));
    assert!(data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
}

#[test]
fn leaves_the_old_copy_when_it_cant_write_the_new_one() {
    let (root, installed) = world();
    // A file where the new copy would be written.
    fs::write(installed[1].with_file_name("LFGPlus_Data_Forever_US.new"), "in the way").expect("blocker");
    let mut site = Site::default().answer(FOREVER_US, new("LFGPlus_Data_Forever_US", "2026-11-30", "\"us1\""));
    let (mut tags, mut journal) = (BTreeMap::new(), Vec::new());
    assert!(!data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
    assert!(installed[1].join("Data_0001.lua").exists());
    assert!(!tags.contains_key(&installed[1]));
    assert!(journal.iter().any(|l| l.starts_with("couldn't update ")));
}

#[test]
fn cleans_up_what_an_earlier_update_left_behind() {
    let (root, installed) = world();
    for leftover in ["LFGPlus_Data_Forever_US.new", "LFGPlus_Data_Forever_US.old"] {
        let dir = installed[1].with_file_name(leftover);
        fs::create_dir_all(&dir).expect("leftover");
        fs::write(dir.join("x.lua"), "").expect("leftover file");
    }
    let mut site = Site::default()
        .answer(FOREVER_US, Ok(Fetched::New { tag: None, zip: data_zip("LFGPlus_Data_Forever_US", "d") }));
    let (mut tags, mut journal) = (BTreeMap::from([(installed[1].clone(), "\"old\"".to_string())]), Vec::new());
    assert!(data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
    assert!(!installed[1].with_file_name("LFGPlus_Data_Forever_US.new").exists());
    assert!(!installed[1].with_file_name("LFGPlus_Data_Forever_US.old").exists());
    assert!(!tags.contains_key(&installed[1]), "a download without a tag leaves none to ask with");
}

#[test]
fn forgets_copies_that_were_removed() {
    let (root, installed) = world();
    let gone = root.path().join("_beta_").join("Interface").join("AddOns").join("LFGPlus_Data_Retail_US");
    let mut tags = BTreeMap::from([(gone, "\"r\"".to_string()), (installed[0].clone(), "\"eu\"".to_string())]);
    let (mut site, mut journal) = (Site::default(), Vec::new());
    assert!(data::refresh(SITE, &[root.path().to_path_buf()], &mut tags, &mut site, &mut journal));
    assert_eq!(tags.into_keys().collect::<Vec<_>>(), vec![installed[0].clone()]);
}

struct NoUploads;

impl Uploader for NoUploads {
    fn upload(&mut self, _lines: &[String]) -> Result<(), UploadError> {
        Ok(())
    }
}

#[test]
fn remembers_the_tags_in_its_state_file() {
    let (root, installed) = world();
    let state_dir = tempfile::tempdir().expect("state");
    let state_file = state_dir.path().join("state.txt");
    let mut engine = Engine::new(NoUploads, state_file.clone());
    engine.choose_wow(root.path().to_path_buf());
    let mut site = Site::default().answer(FOREVER_US, new("LFGPlus_Data_Forever_US", "2026-11-30", "\"us1\""));
    assert!(engine.refresh_data(SITE, &mut site, 1_000));
    let saved = fs::read_to_string(&state_file).expect("state");
    assert!(saved.contains(&format!("data\t\"us1\"\t{}\n", installed[1].display())), "{saved}");
    assert!(saved.contains("datachecked\t1000\n"), "when it looked, so a restart doesn't look again at once");
    assert!(engine.refresh_data(SITE, &mut Site::default(), 1_000), "nothing new, nothing to save");

    // A look that fails keeps the time of the last good one.
    let mut down = Site::default().answer(FOREVER_US, Err("couldn't reach the site".into()));
    assert!(!engine.refresh_data(SITE, &mut down, 2_000));
    assert_eq!(engine.state.data_checked, Some(1_000));
}

#[test]
fn asks_for_nothing_once_turned_off() {
    let (root, installed) = world();
    let state_dir = tempfile::tempdir().expect("state");
    let state_file = state_dir.path().join("state.txt");
    let mut engine = Engine::new(NoUploads, state_file.clone());
    engine.choose_wow(root.path().to_path_buf());
    assert!(engine.state.update_data, "on from the start");
    engine.set_update_data(false);
    assert!(fs::read_to_string(&state_file).expect("state").contains("updatedata\t0\n"));
    let mut site = Site::default().answer(FOREVER_US, new("LFGPlus_Data_Forever_US", "2026-11-30", "\"us1\""));
    assert!(engine.refresh_data(SITE, &mut site, 1_000));
    assert!(site.asked.is_empty());
    assert_eq!(engine.state.data_checked, None, "turned off, it never looked");
    assert!(installed[1].join("Data_0001.lua").exists());

    let mut engine = Engine::new(NoUploads, state_file.clone());
    assert!(!engine.state.update_data, "the choice sticks");
    engine.set_update_data(true);
    assert!(engine.refresh_data(SITE, &mut site, 1_000));
    assert_eq!(site.asked.len(), 3);
    assert!(!installed[1].join("Data_0001.lua").exists());
}

#[test]
fn downloads_over_http() {
    let zip = data_zip("LFGPlus_Data_Forever_US", "2026-11-30");
    let (site, rx) = serve_bytes(vec![
        (200, vec![("ETag", "\"us1\"".into())], zip.clone()),
        (304, Vec::new(), Vec::new()),
        (404, Vec::new(), b"no".to_vec()),
        (500, Vec::new(), Vec::new()),
        (200, vec![("ETag", "bad\ttag".into())], zip.clone()),
    ]);
    let url = format!("{site}/addon-data/forever/us/latest.zip");
    let mut http = HttpFetch::new();
    assert_eq!(http.fetch(&url, None), Ok(Fetched::New { tag: Some("\"us1\"".into()), zip: zip.clone() }));
    let asked = rx.recv().expect("request");
    assert_eq!((asked.method.as_str(), asked.path.as_str()), ("GET", "/addon-data/forever/us/latest.zip"));
    assert_eq!(asked.header("User-Agent"), Some(lfgplus_helper::user_agent().as_str()));
    assert!(asked.header("User-Agent").is_some_and(|ua| ua.starts_with("LFG+/") && ua.contains(" (helper; ")));
    assert_eq!(asked.header("If-None-Match"), None);
    assert_eq!(asked.header("Cookie"), None);

    assert_eq!(http.fetch(&url, Some("\"us1\"")), Ok(Fetched::Same));
    assert_eq!(rx.recv().expect("request").header("If-None-Match"), Some("\"us1\""));
    assert_eq!(http.fetch(&url, None), Ok(Fetched::Missing));
    assert_eq!(http.fetch(&url, None), Err("the site answered 500".into()));
    assert_eq!(http.fetch(&url, None), Ok(Fetched::New { tag: None, zip }), "a tag it couldn't keep is dropped");
    assert!(HttpFetch::default().fetch("http://127.0.0.1:9/latest.zip", None).is_err(), "nothing listening");
}
