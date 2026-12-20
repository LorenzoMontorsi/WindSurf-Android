//! The game's settings in the Windows registry.
//!
//! Many older games keep their configuration in the registry, written by their setup
//! program (Mafia: HKCU\Software\Illusion Softworks\Mafia). The packed APK starts with an
//! empty Wine registry, so such a game would open its setup on every start; and setup
//! programs often fail under Wine. The keys are copied from this PC into the APK, which
//! imports them on the game's first start.

use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

/// Stands for the game folder in the exported .reg; the app puts the real path back.
pub const GAME_DIR: &str = "@@WINDSURF_GAME_DIR@@";

fn reg() -> Command {
    let mut c = Command::new("reg.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn exists(key: &str) -> bool {
    reg().args(["query", key]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Immediate subkeys of a key (full names).
fn subkeys(key: &str) -> Vec<String> {
    let Ok(o) = reg().args(["query", key]).output() else { return Vec::new() };
    let prefix = format!("{}\\", key.to_ascii_lowercase());
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| short_root(l.trim()))
        .filter(|l| l.to_ascii_lowercase().starts_with(&prefix) && !l[prefix.len()..].contains('\\'))
        .collect()
}

/// HKEY_CURRENT_USER\... -> HKCU\..., as `reg query` prints the long names.
fn short_root(key: &str) -> String {
    for (long, short) in [("HKEY_CURRENT_USER\\", "HKCU\\"), ("HKEY_LOCAL_MACHINE\\", "HKLM\\")] {
        if key.len() >= long.len() && key[..long.len()].eq_ignore_ascii_case(long) {
            return format!("{short}{}", &key[long.len()..]);
        }
    }
    key.to_string()
}

/// CompanyName and ProductName of a program.
fn company_product(exe: &Path) -> (Option<String>, Option<String>) {
    let Ok(bytes) = std::fs::read(exe) else { return (None, None) };
    let Ok(pe) = pelite::PeFile::from_bytes(&bytes) else { return (None, None) };
    let Ok(res) = pe.resources() else { return (None, None) };
    let Ok(vi) = res.version_info() else { return (None, None) };
    let clean = |s: Option<String>| s.map(|s| s.trim().trim_end_matches('\0').trim().to_string()).filter(|s| !s.is_empty());
    for &lang in vi.translation() {
        let c = clean(vi.value(lang, "CompanyName"));
        let p = clean(vi.value(lang, "ProductName"));
        if c.is_some() || p.is_some() {
            return (c, p);
        }
    }
    (None, None)
}

fn simplify(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Registry keys of this PC that probably hold the game's settings.
pub fn suggest(exe: &Path, title: &str) -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let (company, product) = company_product(exe);
    let folder = exe.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let names: Vec<String> = [product.clone(), Some(title.to_string()), Some(folder)]
        .into_iter()
        .flatten()
        .map(|n| simplify(&n))
        .filter(|n| n.len() >= 3)
        .collect();
    let matches = |key: &str| {
        let leaf = simplify(key.rsplit('\\').next().unwrap_or(""));
        leaf.len() >= 3 && names.iter().any(|n| n.starts_with(&leaf) || leaf.starts_with(n.as_str()))
    };
    let roots = ["HKCU\\Software", "HKLM\\Software\\WOW6432Node", "HKLM\\Software"];
    let mut found = Vec::new();
    for root in roots {
        if let Some(company) = &company {
            let base = format!("{root}\\{company}");
            if exists(&base) {
                found.extend(subkeys(&base).into_iter().filter(|k| matches(k)));
            }
        }
        if let Some(product) = &product {
            let k = format!("{root}\\{product}");
            if exists(&k) {
                found.push(k);
            }
        }
    }
    // keys that only hold an uninstaller or a store's bookkeeping do not help the game
    found.retain(|k| {
        let l = k.to_ascii_lowercase();
        !l.contains("\\microsoft\\") && !l.contains("gog.com") && !l.contains("\\valve\\")
    });
    found.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    found
}

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn replace_ci(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    let lower = text.to_lowercase();
    let from_l = from.to_lowercase();
    if lower.len() != text.len() {
        return text.replace(from, to); // lowercase changed byte offsets: exact match only
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(p) = lower[i..].find(&from_l) {
        out.push_str(&text[i..i + p]);
        out.push_str(to);
        i += p + from.len();
    }
    out.push_str(&text[i..]);
    out
}

/// The keys as one .reg file (UTF-16 with a BOM, as regedit writes it), with the game
/// folder replaced by [`GAME_DIR`].
pub fn export(keys: &[String], folder: &Path) -> Result<Vec<u8>> {
    let tmp = std::env::temp_dir().join(format!("windsurf-pack-{}.reg", std::process::id()));
    let mut body = String::new();
    for key in keys {
        let o = reg().args(["export", key]).arg(&tmp).arg("/y").output().context("cannot run reg.exe")?;
        if !o.status.success() {
            bail!("cannot read the registry key {key}");
        }
        let text = decode(&std::fs::read(&tmp)?);
        let _ = std::fs::remove_file(&tmp);
        // drop the header line: one is written for the whole file
        let rest = text.trim_start_matches('\u{feff}').splitn(2, '\n').nth(1).unwrap_or("");
        body.push_str(rest.trim_end());
        body.push_str("\r\n\r\n");
    }
    let dir = folder.display().to_string();
    let dir = dir.trim_end_matches('\\');
    body = replace_ci(&body, &dir.replace('\\', "\\\\"), GAME_DIR);
    let text = format!("Windows Registry Editor Version 5.00\r\n\r\n{body}");
    let mut out = vec![0xff, 0xfe];
    for u in text.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    Ok(out)
}
