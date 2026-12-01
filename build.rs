//! Sets the helper's version, and gives the Windows .exe its icon (assets/app.ico, drawn by tools/make-icon.py), the
//! name, publisher and version Windows shows in its properties, and a manifest asking for Windows' current dialog
//! controls (assets/app.manifest), without which its windows couldn't have buttons of their own.
//!
//! The version comes from LFGPLUS_HELPER_VERSION, which the release build sets to the commit's time
//! (year.month.day.hourminutesecond). Any other build is `dev`. The commit it was built from (its first 12 hex digits)
//! comes from GITHUB_SHA in CI, else from git, else it's `unknown`. Both go into the User-Agent of every request.

use std::process::Command;

/// What git says for `args` in this folder, trimmed; None when git isn't there or fails.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_owned())
}

/// The commit being built: its first 12 hex digits.
fn commit() -> String {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    // Build again when HEAD moves (a commit, a checkout).
    for path in ["HEAD", "logs/HEAD"] {
        if let Some(file) = git(&["rev-parse", "--git-path", path]).filter(|f| std::path::Path::new(f).exists()) {
            println!("cargo:rerun-if-changed={file}");
        }
    }
    let sha = std::env::var("GITHUB_SHA").ok().filter(|s| !s.is_empty()).or_else(|| git(&["rev-parse", "HEAD"]));
    sha.map(|s| s.chars().take(12).collect::<String>())
        .filter(|s| s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_else(|| "unknown".into())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-env-changed=LFGPLUS_HELPER_VERSION");
    let version = std::env::var("LFGPLUS_HELPER_VERSION")
        .ok()
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        .unwrap_or_else(|| "dev".into());
    println!("cargo:rustc-env=LFGPLUS_HELPER_VERSION={version}");
    println!("cargo:rustc-env=LFGPLUS_HELPER_COMMIT={}", commit());
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/app.ico")
            .set_manifest_file("assets/app.manifest")
            .set("ProductName", "LFG+ Helper")
            .set("FileDescription", "LFG+ Helper")
            .set("ProductVersion", &version)
            .set("CompanyName", "Jolly Cooperation LLC")
            .set("LegalCopyright", "All rights reserved - Jolly Cooperation LLC");
        if let Err(e) = resource.compile() {
            panic!("couldn't add the icon to the .exe: {e}");
        }
    }
}
