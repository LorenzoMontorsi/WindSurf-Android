//! `windsurf-launch.exe` — first program the Android app runs inside Wine.
//!
//! It is built for ARM64 Windows, so it runs natively (no x86 emulation),
//! and as a GUI-subsystem program, so no console window appears.
//!
//! Usage: `windsurf-launch.exe <plan file>`
//!
//! The plan is a UTF-8 text file written by the app, one step per line,
//! fields separated by TAB:
//!
//! ```text
//! reg   HKCU|HKLM  key\path  value-name (empty: default)  sz|dword  data
//! copy  source  destination        (skipped if the destination has the same size)
//! run   program  arguments  working-directory
//! msi   package.msi
//! ```
//!
//! `run` and `msi` wait for the program to exit; the exit code is passed on.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod plan;

use plan::Step;

fn main() {
    let path = match std::env::args_os().nth(1) {
        Some(p) => p,
        None => fail("usage: windsurf-launch.exe <plan file>"),
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => fail(&format!("cannot read {}: {e}", path.to_string_lossy())),
    };
    let steps = match plan::parse(&text) {
        Ok(s) => s,
        Err(e) => fail(&e),
    };
    let mut code = 0;
    for step in steps {
        match exec(&step) {
            Ok(c) => code = c,
            Err(e) => fail(&e),
        }
    }
    std::process::exit(code as i32);
}

fn exec(step: &Step) -> Result<u32, String> {
    match step {
        Step::Reg { root, key, name, value } => sys::set_reg(*root, key, name, value).map(|_| 0),
        Step::Copy { from, to } => {
            let same = match (std::fs::metadata(from), std::fs::metadata(to)) {
                (Ok(a), Ok(b)) => a.len() == b.len(),
                _ => false,
            };
            if !same {
                if let Some(dir) = std::path::Path::new(to).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                std::fs::copy(from, to).map_err(|e| format!("copy {from} -> {to}: {e}"))?;
            }
            Ok(0)
        }
        Step::Run { program, args, cwd } => {
            let cmdline = plan::command_line(program, args);
            sys::run_and_wait(&cmdline, cwd.as_deref())
        }
        Step::Msi { package } => {
            let cmdline = format!("msiexec.exe /i {}", plan::quote(package));
            let dir = std::path::Path::new(package).parent().map(|d| d.to_string_lossy().into_owned());
            sys::run_and_wait(&cmdline, dir.as_deref())
        }
    }
}

fn fail(msg: &str) -> ! {
    sys::message_box(msg);
    std::process::exit(1);
}

#[cfg(windows)]
mod sys {
    use super::plan::{RegRoot, RegValue};
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_FAILED};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE,
        REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, GetExitCodeProcess, WaitForSingleObject, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn set_reg(root: RegRoot, key: &str, name: &str, value: &RegValue) -> Result<(), String> {
        let root = match root {
            RegRoot::CurrentUser => HKEY_CURRENT_USER,
            RegRoot::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        unsafe {
            let mut hkey: HKEY = core::ptr::null_mut();
            let k = wide(key);
            let rc = RegCreateKeyExW(root, k.as_ptr(), 0, core::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, core::ptr::null(), &mut hkey, core::ptr::null_mut());
            if rc != 0 {
                return Err(format!("RegCreateKeyEx {key}: error {rc}"));
            }
            let n = wide(name);
            let name_ptr = if name.is_empty() { core::ptr::null() } else { n.as_ptr() };
            let rc = match value {
                RegValue::Sz(s) => {
                    let data = wide(s);
                    RegSetValueExW(hkey, name_ptr, 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32)
                }
                RegValue::Dword(d) => RegSetValueExW(hkey, name_ptr, 0, REG_DWORD, d.to_le_bytes().as_ptr(), 4),
            };
            RegCloseKey(hkey);
            if rc != 0 {
                return Err(format!("RegSetValueEx {key}\\{name}: error {rc}"));
            }
        }
        Ok(())
    }

    pub fn run_and_wait(cmdline: &str, cwd: Option<&str>) -> Result<u32, String> {
        unsafe {
            let mut cmd = wide(cmdline);
            let dir = cwd.filter(|d| !d.is_empty()).map(wide);
            let mut si: STARTUPINFOW = core::mem::zeroed();
            si.cb = core::mem::size_of::<STARTUPINFOW>() as u32;
            let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
            let ok = CreateProcessW(
                core::ptr::null(),
                cmd.as_mut_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                0,
                core::ptr::null(),
                dir.as_ref().map_or(core::ptr::null(), |d| d.as_ptr()),
                &si,
                &mut pi,
            );
            if ok == 0 {
                let err = std::io::Error::last_os_error();
                return Err(format!("Cannot start {cmdline}\n\n{err}"));
            }
            CloseHandle(pi.hThread);
            let mut code = 0u32;
            if WaitForSingleObject(pi.hProcess, INFINITE) != WAIT_FAILED {
                GetExitCodeProcess(pi.hProcess, &mut code);
            }
            CloseHandle(pi.hProcess);
            Ok(code)
        }
    }

    pub fn message_box(msg: &str) {
        let text = wide(msg);
        let title = wide("WindSurf");
        unsafe { MessageBoxW(core::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
}

#[cfg(not(windows))]
mod sys {
    use super::plan::{RegRoot, RegValue};

    pub fn set_reg(_: RegRoot, _: &str, _: &str, _: &RegValue) -> Result<(), String> {
        Err("registry is only available on Windows".into())
    }
    pub fn run_and_wait(cmdline: &str, _: Option<&str>) -> Result<u32, String> {
        Err(format!("cannot run {cmdline}: not on Windows"))
    }
    pub fn message_box(msg: &str) {
        eprintln!("{msg}");
    }
}
