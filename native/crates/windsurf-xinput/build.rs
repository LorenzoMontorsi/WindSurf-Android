// Exports by ordinal only (XInputGetStateEx and friends), which Rust has no
// attribute for. Each one is implemented under an internal name.
//
// MSVC: the ordinals are added with /EXPORT next to the .def rustc generates.
// MinGW/llvm-mingw: a .def given to the linker replaces rustc's export list,
// so ours lists every export, named ones included.

/// (name, stdcall argument bytes on x86)
const NAMED: [(&str, u32); 8] = [
    ("XInputGetState", 8),
    ("XInputSetState", 8),
    ("XInputGetCapabilities", 12),
    ("XInputEnable", 4),
    ("XInputGetDSoundAudioDeviceGuids", 12),
    ("XInputGetBatteryInformation", 12),
    ("XInputGetKeystroke", 12),
    ("XInputGetAudioDeviceIds", 20),
];

/// (public name, ordinal, internal name, stdcall argument bytes on x86)
const ORDINALS: [(&str, u32, &str, u32); 5] = [
    ("XInputGetStateEx", 100, "ws_get_state_ex", 8),
    ("XInputWaitForGuideButton", 101, "ws_wait_for_guide_button", 12),
    ("XInputCancelGuideButtonWait", 102, "ws_cancel_guide_button_wait", 4),
    ("XInputPowerOffController", 103, "ws_power_off_controller", 4),
    ("XInputGetCapabilitiesEx", 108, "ws_get_capabilities_ex", 16),
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap();
    if !target.contains("windows") {
        return;
    }
    let x86 = target.starts_with("i686") || target.starts_with("i586");
    if target.ends_with("msvc") {
        for (name, ord, internal, args) in ORDINALS {
            let sym = if x86 { format!("_{internal}@{args}") } else { internal.to_string() };
            println!("cargo:rustc-cdylib-link-arg=/EXPORT:{name}={sym},@{ord},NONAME");
        }
    } else {
        let deco = |name: &str, args: u32| if x86 { format!("{name}@{args}") } else { name.to_string() };
        let mut def = String::from("EXPORTS\n");
        for (name, args) in NAMED {
            def += &format!("    {name}={}\n", deco(name, args));
        }
        for (name, ord, internal, args) in ORDINALS {
            def += &format!("    {name}={} @{ord} NONAME\n", deco(internal, args));
        }
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("exports.def");
        std::fs::write(&out, def).unwrap();
        println!("cargo:rustc-cdylib-link-arg={}", out.display());
    }
}
