//! Builds the game APK: WindSurf's APK + assets/game/{game.json,game.tar.zst}, with its own
//! package name, label and icon, signed with the local key.

use crate::{arsc, axml, icon, registry, sign, template, zip};
use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Where the work is: shown by the UI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Template,
    Payload,
    Apk,
    Sign,
}

#[derive(Clone, Debug)]
pub enum IconSource {
    /// The game's program icon, if it has one.
    FromExe,
    File(PathBuf),
    /// WindSurf's own icon.
    Keep,
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// "vulkan", "opengl" or "gdi"
    pub renderer: String,
    pub dxvk: bool,
    /// "keyboard" or "xinput"
    pub input_mode: String,
    pub show_overlay: bool,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub folder: PathBuf,
    /// The program, relative to `folder`.
    pub exe: String,
    pub args: String,
    pub title: String,
    pub package: String,
    pub icon: IconSource,
    /// None: the latest release from GitHub for `gpu`.
    pub template: Option<PathBuf>,
    /// "adreno" or "mali": which WindSurf build to download.
    pub gpu: String,
    pub out: PathBuf,
    pub settings: Settings,
    /// Registry keys of this PC to carry over (see registry.rs).
    pub registry: Vec<String>,
    /// Put the game in its own file even when it would fit in the APK.
    pub separate_data: bool,
}

pub struct Done {
    pub out: PathBuf,
    pub size: u64,
    pub package: String,
    pub certificate_sha256: String,
    /// The game's data, when it does not fit in the APK: copied to the phone next to it.
    pub data_file: Option<PathBuf>,
}

/// A package name from the game's title: windsurf.game.<letters and digits>.
pub fn package_for(title: &str) -> String {
    let mut slug: String = title
        .chars()
        .filter_map(|c| {
            let c = c.to_ascii_lowercase();
            c.is_ascii_alphanumeric().then_some(c)
        })
        .take(40)
        .collect();
    if slug.is_empty() {
        slug = "game".into();
    }
    if slug.as_bytes()[0].is_ascii_digit() {
        slug.insert(0, 'g');
    }
    format!("windsurf.game.{slug}")
}

pub fn valid_package(p: &str) -> bool {
    let parts: Vec<&str> = p.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|s| {
            let b = s.as_bytes();
            !b.is_empty() && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        })
}

/// The .exe files in `folder`, relative, '/'-separated, the most likely game first.
pub fn find_programs(folder: &Path) -> Vec<String> {
    let mut found: Vec<(i64, String)> = walkdir::WalkDir::new(folder)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let rel = e.path().strip_prefix(folder).ok()?.to_string_lossy().replace('\\', "/");
            if !rel.to_ascii_lowercase().ends_with(".exe") {
                return None;
            }
            let lower = rel.to_ascii_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower).to_string();
            let mut score = -(rel.matches('/').count() as i64) * 10;
            for bad in ["unins", "setup", "install", "config", "crash", "report", "update", "redist", "vcredist", "dxsetup", "dotnet", "launcher"] {
                if name.contains(bad) {
                    score -= 50;
                }
            }
            score += (e.metadata().map(|m| m.len()).unwrap_or(0) / (1 << 20)) as i64;
            Some((score, rel))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, r)| r).collect()
}

struct CrcCount<W> {
    inner: W,
    crc: crc32fast::Hasher,
    count: u64,
}

impl<W: Write> Write for CrcCount<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.crc.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct Progress<'a, R> {
    inner: R,
    done: &'a mut u64,
    total: u64,
    report: &'a mut dyn FnMut(Stage, f32),
}

impl<R: Read> Read for Progress<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let before = *self.done >> 24;
        *self.done += n as u64;
        if *self.done >> 24 != before {
            (self.report)(Stage::Payload, *self.done as f32 / self.total.max(1) as f32);
        }
        Ok(n)
    }
}

/// Packs `folder` into a zstd-compressed tar at `dest`. Returns (crc32, size).
fn make_payload(folder: &Path, dest: &Path, skip: &[&Path], report: &mut dyn FnMut(Stage, f32)) -> Result<(u32, u64)> {
    let entries: Vec<walkdir::DirEntry> = walkdir::WalkDir::new(folder)
        .sort_by_file_name()
        .into_iter()
        .collect::<Result<_, _>>()
        .context("cannot read the game folder")?;
    let total: u64 = entries.iter().filter(|e| e.file_type().is_file()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();

    let out = CrcCount { inner: BufWriter::with_capacity(1 << 20, File::create(dest)?), crc: crc32fast::Hasher::new(), count: 0 };
    let mut enc = zstd::stream::write::Encoder::new(out, 3)?;
    let threads = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);
    enc.multithread(threads)?;
    let mut tar = tar::Builder::new(enc);
    tar.mode(tar::HeaderMode::Deterministic);
    let mut done = 0u64;
    for e in &entries {
        let rel = e.path().strip_prefix(folder)?;
        if rel.as_os_str().is_empty() || skip.contains(&e.path()) {
            continue;
        }
        let name = rel.to_string_lossy().replace('\\', "/");
        let mut h = tar::Header::new_gnu();
        if e.file_type().is_dir() {
            h.set_entry_type(tar::EntryType::Directory);
            h.set_mode(0o755);
            h.set_size(0);
            tar.append_data(&mut h, format!("{name}/"), io::empty())?;
        } else if e.file_type().is_file() {
            let len = e.metadata()?.len();
            h.set_entry_type(tar::EntryType::Regular);
            h.set_mode(0o644);
            h.set_size(len);
            let f = File::open(e.path()).with_context(|| format!("cannot read {}", e.path().display()))?;
            let r = Progress { inner: f, done: &mut done, total, report: &mut *report };
            tar.append_data(&mut h, &name, r)?;
        }
    }
    let enc = tar.into_inner()?;
    let mut out = enc.finish()?;
    out.flush()?;
    let crc = out.crc.clone().finalize();
    Ok((crc, out.count))
}

fn is_signature_file(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("META-INF/") else { return false };
    if rest.contains('/') {
        return false;
    }
    let upper = rest.to_ascii_uppercase();
    upper == "MANIFEST.MF" || [".SF", ".RSA", ".DSA", ".EC"].iter().any(|s| upper.ends_with(s))
}

pub fn run(opts: &Options, report: &mut dyn FnMut(Stage, f32, &str)) -> Result<Done> {
    if !valid_package(&opts.package) {
        bail!("invalid package name: {}", opts.package);
    }
    let exe_path = opts.folder.join(&opts.exe);
    if !exe_path.is_file() {
        bail!("{} not found", exe_path.display());
    }

    // 1. WindSurf's APK
    let template = match &opts.template {
        Some(t) => t.clone(),
        None => template::latest(&opts.gpu, &mut |f, tag| report(Stage::Template, f, tag))?,
    };
    let mut tf = File::open(&template).with_context(|| format!("cannot open {}", template.display()))?;
    let entries = zip::read_entries(&mut tf)?;
    let find = |name: &str| entries.iter().find(|e| e.name == name);
    let mut supported = false;
    let mut supports_data_file = false;
    for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
        let dex = zip::read_entry(&mut tf, e)?;
        supported |= dex.windows(8).any(|w| w == b"GamePack");
        supports_data_file |= dex.windows(9).any(|w| w == b"data_file");
    }
    if !supported {
        if opts.template.is_none() {
            bail!(
                "the latest WindSurf release ({}) cannot carry games yet: WindSurf 0.4.0 or later is needed. \
                 Choose a newer WindSurf APK under Advanced (command line: --template FILE.apk).",
                template.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            );
        }
        bail!("{} is too old to carry a game: WindSurf 0.4.0 or later is needed", template.display());
    }

    // 2. manifest and icon
    let manifest = zip::read_entry(&mut tf, find("AndroidManifest.xml").context("no AndroidManifest.xml")?)?;
    let (manifest, info) = axml::patch_manifest(&manifest, &opts.package, &opts.title)?;
    let mut replaced: Vec<(String, Vec<u8>)> = vec![("AndroidManifest.xml".into(), manifest)];
    let picture = match &opts.icon {
        IconSource::Keep => None,
        IconSource::FromExe => icon::from_exe(&exe_path).ok(),
        IconSource::File(p) => Some(icon::from_file(p).with_context(|| format!("icon {}", p.display()))?),
    };
    if let (Some(pic), Some(icon_id)) = (picture, info.icon) {
        let arsc = zip::read_entry(&mut tf, find("resources.arsc").context("no resources.arsc")?)?;
        for path in arsc::file_paths(&arsc, icon_id)? {
            let Some(e) = find(&path) else { continue };
            let old = zip::read_entry(&mut tf, e)?;
            if let Some(w) = icon::png_width(&old) {
                replaced.push((path, icon::png(&pic, w)?));
            }
        }
    }

    // 3. the game
    let out_dir = opts.out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(out_dir)?;
    let payload = out_dir.join(format!(".{}.payload.tmp", opts.package));
    let tmp_apk = out_dir.join(format!(".{}.apk.tmp", opts.package));
    let stem = opts.out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| opts.package.clone());
    let data_name = format!("{stem}.obb");
    let data_path = out_dir.join(&data_name);
    let result = (|| -> Result<Done> {
        let (crc, size) = make_payload(&opts.folder, &payload, &[&opts.out, &data_path, &tmp_apk, &payload], &mut |s, f| report(s, f, ""))?;
        // Android reads no zip64: an APK stays under 4 GiB, else the game goes in its own file
        let separate = opts.separate_data || fs::metadata(&template)?.len() + size > u32::MAX as u64 - (64 << 20);
        if separate && !supports_data_file {
            bail!(
                "the game does not fit in an APK (4 GiB at most), and {} cannot read it from a separate file: \
                 WindSurf 0.4.1 or later is needed",
                template.display()
            );
        }
        let reg = if opts.registry.is_empty() { None } else { Some(registry::export(&opts.registry, &opts.folder)?) };
        let mut game_json = serde_json::json!({
            "id": opts.package,
            "title": opts.title,
            "exe": opts.exe,
            "args": opts.args,
            "version": format!("{crc:08x}-{size:x}"),
            "settings": {
                "renderer": opts.settings.renderer,
                "dxvk": opts.settings.dxvk,
                "input_mode": opts.settings.input_mode,
                "show_overlay": opts.settings.show_overlay,
            },
        });
        if separate {
            game_json["data_file"] = data_name.clone().into();
            game_json["data_size"] = size.into();
        }
        if let Some(reg) = &reg {
            game_json["registry"] = format!("{:08x}", crc32fast::hash(reg)).into();
        }

        // 4. the APK
        let mut w = zip::Writer::new(File::options().read(true).write(true).create(true).truncate(true).open(&tmp_apk)?);
        let total = entries.len() as f32;
        for (i, e) in entries.iter().enumerate() {
            report(Stage::Apk, i as f32 / total, "");
            if is_signature_file(&e.name) || e.name.starts_with("assets/game/") {
                continue;
            }
            if let Some((_, data)) = replaced.iter().find(|(n, _)| *n == e.name) {
                w.add_bytes(&e.name, data, e.method == zip::DEFLATED)?;
                continue;
            }
            let align = if e.method == zip::STORED && e.name.ends_with(".so") { 4096 } else { 4 };
            tf.seek(SeekFrom::Start(e.data_offset))?;
            w.add_raw(&e.name, e.method, e.crc, e.compressed_size, e.size, &mut tf, align)?;
        }
        if let Some(reg) = &reg {
            w.add_bytes("assets/game/registry.reg", reg, true)?;
        }
        w.add_bytes("assets/game/game.json", serde_json::to_string_pretty(&game_json)?.as_bytes(), true)?;
        if separate {
            if data_path.exists() {
                fs::remove_file(&data_path)?;
            }
            fs::rename(&payload, &data_path)?;
        } else {
            let mut pf = File::open(&payload)?;
            w.add_raw("assets/game/game.tar.zst", zip::STORED, crc, size, size, &mut pf, 4)?;
            drop(pf);
            let _ = fs::remove_file(&payload);
            if data_path.exists() {
                let _ = fs::remove_file(&data_path); // from an earlier, bigger version of the game
            }
        }

        // 5. signature
        let key = sign::Key::load_or_create(&sign::key_dir())?;
        let finished = w.finish()?;
        sign::sign(finished, &key, &mut |f| report(Stage::Sign, f, ""))?;
        if opts.out.exists() {
            fs::remove_file(&opts.out)?;
        }
        fs::rename(&tmp_apk, &opts.out)?;
        Ok(Done {
            size: fs::metadata(&opts.out)?.len(),
            out: opts.out.clone(),
            package: opts.package.clone(),
            certificate_sha256: key.certificate_sha256(),
            data_file: separate.then(|| data_path.clone()),
        })
    })();
    let _ = fs::remove_file(&payload);
    let _ = fs::remove_file(&tmp_apk);
    result
}
