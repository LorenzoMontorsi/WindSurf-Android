//! Parsing of the launch plan written by the Android app.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegRoot {
    CurrentUser,
    LocalMachine,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    Sz(String),
    Dword(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Reg { root: RegRoot, key: String, name: String, value: RegValue },
    Copy { from: String, to: String },
    Run { program: String, args: String, cwd: Option<String> },
    Msi { package: String },
}

pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let bad = || format!("plan line {}: malformed: {line}", n + 1);
        let step = match f[0] {
            "reg" if f.len() == 6 => {
                let root = match f[1] {
                    "HKCU" => RegRoot::CurrentUser,
                    "HKLM" => RegRoot::LocalMachine,
                    _ => return Err(bad()),
                };
                let value = match f[4] {
                    "sz" => RegValue::Sz(f[5].to_string()),
                    "dword" => RegValue::Dword(f[5].parse().map_err(|_| bad())?),
                    _ => return Err(bad()),
                };
                Step::Reg { root, key: f[2].to_string(), name: f[3].to_string(), value }
            }
            "copy" if f.len() == 3 => Step::Copy { from: f[1].to_string(), to: f[2].to_string() },
            "run" if (2..=4).contains(&f.len()) => Step::Run {
                program: f[1].to_string(),
                args: f.get(2).copied().unwrap_or("").to_string(),
                cwd: f.get(3).filter(|s| !s.is_empty()).map(|s| s.to_string()),
            },
            "msi" if f.len() == 2 => Step::Msi { package: f[1].to_string() },
            _ => return Err(bad()),
        };
        steps.push(step);
    }
    Ok(steps)
}

/// Quotes one argument for CreateProcess the way the MSVC runtime parses it.
pub fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

pub fn command_line(program: &str, args: &str) -> String {
    let mut s = quote(program);
    if !args.is_empty() {
        s.push(' ');
        s.push_str(args);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plan() {
        let text = "# comment\nreg\tHKCU\tSoftware\\Wine\\Direct3D\trenderer\tsz\tvulkan\nreg\tHKLM\tSoftware\\Microsoft\\Wow64\\x86\t\tsz\tlibwow64fex.dll\nreg\tHKCU\tK\tN\tdword\t7\ncopy\tZ:\\a.dll\tC:\\windows\\system32\\a.dll\r\nrun\tD:\\Games\\My Game\\game.exe\t-windowed\tD:\\Games\\My Game\nmsi\tD:\\setup.msi\n";
        let s = parse(text).unwrap();
        assert_eq!(s.len(), 6);
        assert_eq!(s[1], Step::Reg { root: RegRoot::LocalMachine, key: "Software\\Microsoft\\Wow64\\x86".into(), name: "".into(), value: RegValue::Sz("libwow64fex.dll".into()) });
        assert_eq!(s[2], Step::Reg { root: RegRoot::CurrentUser, key: "K".into(), name: "N".into(), value: RegValue::Dword(7) });
        assert_eq!(s[3], Step::Copy { from: "Z:\\a.dll".into(), to: "C:\\windows\\system32\\a.dll".into() });
        assert_eq!(s[4], Step::Run { program: "D:\\Games\\My Game\\game.exe".into(), args: "-windowed".into(), cwd: Some("D:\\Games\\My Game".into()) });
        assert_eq!(s[5], Step::Msi { package: "D:\\setup.msi".into() });
        assert!(parse("run").is_err());
        assert!(parse("reg\tHKXX\tk\tn\tsz\tv").is_err());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("C:\\a.exe"), "C:\\a.exe");
        assert_eq!(quote("C:\\My Games\\a.exe"), "\"C:\\My Games\\a.exe\"");
        assert_eq!(quote("C:\\dir with space\\"), "\"C:\\dir with space\\\\\"");
        assert_eq!(quote("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(command_line("D:\\x y\\g.exe", "-a"), "\"D:\\x y\\g.exe\" -a");
    }
}
