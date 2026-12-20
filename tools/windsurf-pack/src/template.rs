//! The WindSurf APK the game is packed into: a file the user picked, or the latest
//! release from GitHub (kept in %LOCALAPPDATA%\WindSurf).

use anyhow::{bail, Context, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

const LATEST: &str = "https://api.github.com/repos/LorenzoMontorsi/WindSurf-Android/releases/latest";

fn cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("WindSurf")
}

/// Downloads the latest release APK unless it is cached already.
pub fn latest(progress: &mut dyn FnMut(f32, &str)) -> Result<PathBuf> {
    progress(-1.0, "GitHub");
    let release: serde_json::Value = ureq::get(LATEST)
        .set("User-Agent", "windsurf-pack")
        .set("Accept", "application/vnd.github+json")
        .call()
        .context("cannot reach GitHub")?
        .into_string()
        .map(|s| serde_json::from_str(&s))??;
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let asset = release["assets"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|x| {
                let n = x["name"].as_str().unwrap_or("");
                n.ends_with(".apk") && !n.contains("debug")
            })
        })
        .context("the latest release has no APK")?;
    let url = asset["browser_download_url"].as_str().context("no download URL")?;
    let size = asset["size"].as_u64().unwrap_or(0);

    let dir = cache_dir();
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("WindSurf-Android-{tag}.apk"));
    if dest.is_file() && (size == 0 || fs::metadata(&dest)?.len() == size) {
        return Ok(dest);
    }
    let part = dest.with_extension("part");
    let mut input = ureq::get(url).set("User-Agent", "windsurf-pack").call()?.into_reader();
    let mut out = fs::File::create(&part)?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        done += n as u64;
        progress(if size > 0 { done as f32 / size as f32 } else { -1.0 }, &tag);
    }
    drop(out);
    if size > 0 && done != size {
        bail!("download incomplete ({done} of {size} bytes)");
    }
    fs::rename(&part, &dest)?;
    // keep only this version
    for e in fs::read_dir(&dir)?.flatten() {
        let p = e.path();
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p != dest && n.starts_with("WindSurf-Android-") && n.ends_with(".apk") {
            let _ = fs::remove_file(p);
        }
    }
    Ok(dest)
}
