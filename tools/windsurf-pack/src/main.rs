//! windsurf-pack: makes an Android APK out of a Windows game folder. Installed on the phone,
//! the APK unpacks the game and starts it with WindSurf, without any other step.
//!
//! With no arguments it opens a window; with arguments it works from the command line:
//!   windsurf-pack --folder D:\Games\Mafia --exe Game.exe --title Mafia --out Mafia.apk

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod arsc;
mod axml;
mod gui;
mod icon;
mod pack;
mod registry;
mod sign;
mod template;
mod zip;

use pack::{IconSource, Options, Settings, Stage};
use std::path::PathBuf;

// ------------------------------------------------------------------ command line

fn cli(args: Vec<String>) -> i32 {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
    let mut folder = None;
    let mut exe = None;
    let mut title = None;
    let mut package = None;
    let mut out = None;
    let mut template = None;
    let mut icon = IconSource::FromExe;
    let mut prog_args = String::new();
    let mut reg_keys: Vec<String> = Vec::new();
    let mut reg_auto = true;
    let mut separate_data = false;
    let mut gpu = "adreno".to_string();
    let mut settings = Settings { renderer: "vulkan".into(), dxvk: false, input_mode: "keyboard".into(), show_overlay: true };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().unwrap_or_default();
        match a.as_str() {
            "--folder" => folder = Some(PathBuf::from(val())),
            "--exe" => exe = Some(val().replace('\\', "/")),
            "--title" => title = Some(val()),
            "--package" => package = Some(val()),
            "--out" => out = Some(PathBuf::from(val())),
            "--template" => template = Some(PathBuf::from(val())),
            "--args" => prog_args = val(),
            "--icon" => {
                icon = match val().as_str() {
                    "exe" => IconSource::FromExe,
                    "none" => IconSource::Keep,
                    p => IconSource::File(PathBuf::from(p)),
                }
            }
            "--renderer" => settings.renderer = val(),
            "--dxvk" => settings.dxvk = true,
            "--xinput" => settings.input_mode = "xinput".into(),
            "--no-pad" => settings.show_overlay = false,
            "--reg" => reg_keys.push(val()),
            "--no-reg" => reg_auto = false,
            "--separate-data" => separate_data = true,
            "--gpu" => gpu = val(),
            _ => {
                eprintln!(
                    "usage: windsurf-pack --folder DIR [--exe PATH] [--title NAME] [--package NAME] [--out FILE.apk]\n\
                     \x20      [--template WindSurf.apk] [--args ARGS] [--icon exe|none|FILE] [--renderer vulkan|opengl|gdi]\n\
                     \x20      [--dxvk] [--xinput] [--no-pad] [--reg KEY]... [--no-reg] [--separate-data]\n\
                     \x20      [--gpu adreno|mali]   the phone's GPU: which WindSurf release to download\n\
                     \x20      Without --reg, the game's registry keys are looked for on this PC; --no-reg skips them."
                );
                return 2;
            }
        }
    }
    let Some(folder) = folder else {
        eprintln!("--folder is required");
        return 2;
    };
    let exe = match exe.or_else(|| pack::find_programs(&folder).into_iter().next()) {
        Some(e) => e,
        None => {
            eprintln!("no .exe in {}", folder.display());
            return 1;
        }
    };
    let title = title.unwrap_or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("Game".into()));
    let package = package.unwrap_or_else(|| pack::package_for(&title));
    let out = out.unwrap_or_else(|| PathBuf::from(format!("{title}.apk")));
    if reg_keys.is_empty() && reg_auto {
        reg_keys = registry::suggest(&folder.join(&exe), &title);
    }
    for k in &reg_keys {
        eprintln!("registry: {k}");
    }
    if gpu != "adreno" && gpu != "mali" {
        eprintln!("--gpu must be adreno or mali");
        return 2;
    }
    let opts = Options { folder, exe, args: prog_args, title, package, icon, template, gpu, out, settings, registry: reg_keys, separate_data };
    let mut last = (Stage::Template, -2i32);
    let r = pack::run(&opts, &mut |stage, f, _| {
        let pct = (f * 100.0) as i32;
        if (stage, pct / 10) != (last.0, last.1) {
            last = (stage, pct / 10);
            eprintln!("{stage:?} {}", if f < 0.0 { "…".into() } else { format!("{pct}%") });
        }
    });
    match r {
        Ok(d) => {
            println!("{} ({} MiB, package {}, certificate SHA-256 {})", d.out.display(), d.size >> 20, d.package, d.certificate_sha256);
            if let Some(data) = &d.data_file {
                println!(
                    "{}: the game does not fit in an APK (4 GiB at most), so its data is in this file.\n\
                     Copy it to the phone's Download folder too.",
                    data.display()
                );
            }
            0
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // a folder or .exe dropped on the program's icon opens the window with it
    if let [one] = args.as_slice() {
        if !one.starts_with("--") && std::path::Path::new(one).exists() {
            return gui::run(Some(PathBuf::from(one)));
        }
    }
    if !args.is_empty() {
        std::process::exit(cli(args));
    }
    gui::run(None);
}
