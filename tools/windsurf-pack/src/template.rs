//! The WindSurf APK the game is packed into: a file the user picked, or the latest
//! release from GitHub for the phone's GPU (kept in %LOCALAPPDATA%\WindSurf).
//! Each GPU family has its own releases, tagged vX.Y.Z-adreno and vX.Y.Z-mali.

use anyhow::{bail, Context, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

const RELEASES: &str = "https://api.github.com/repos/LorenzoMontorsi/WindSurf-Android/releases?per_page=30";

fn cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("WindSurf")
}

/// Downloads the latest release APK for `gpu` ("adreno" or "mali") unless it is cached already.
pub fn latest(gpu: &str, progress: &mut dyn FnMut(f32, &str)) -> Result<PathBuf> {
    progress(-1.0, "GitHub");
    let releases: serde_json::Value = ureq::get(RELEASES)
        .set("User-Agent", "windsurf-pack")
        .set("Accept", "application/vnd.github+json")
        .call()
        .context("cannot reach GitHub")?
        .into_string()
        .map(|s| serde_json::from_str(&s))??;
    // newest first; drafts and pre-releases are skipped
    let suffix = format!("-{gpu}");
    let release = releases
        .as_array()
        .and_then(|r| {
            r.iter().find(|x| {
                !x["draft"].as_bool().unwrap_or(false)
                    && !x["prerelease"].as_bool().unwrap_or(false)
                    && x["tag_name"].as_str().unwrap_or("").ends_with(&suffix)
            })
        })
        .with_context(|| format!("no release for {gpu} GPUs on GitHub"))?;
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let asset = release["assets"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|x| {
                let n = x["name"].as_str().unwrap_or("");
                n.ends_with(".apk") && !n.contains("debug")
            })
        })
        .with_context(|| format!("release {tag} has no APK"))?;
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
