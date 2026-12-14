// Exports by ordinal only (XInputGetStateEx and friends), which Rust has no
// attribute for. Each one is implemented under an internal name and exported
// with an explicit /EXPORT, so it does not clash with the .def file rustc
// generates for the cdylib.

fn main() {
    let target = std::env::var("TARGET").unwrap();
    if !target.contains("windows") {
        return;
    }
    let x86 = target.starts_with("i686") || target.starts_with("i586");
    // (public name, ordinal, internal name, stdcall argument bytes on x86)
    let ordinals = [
        ("XInputGetStateEx", 100, "ws_get_state_ex", 8),
        ("XInputWaitForGuideButton", 101, "ws_wait_for_guide_button", 12),
        ("XInputCancelGuideButtonWait", 102, "ws_cancel_guide_button_wait", 4),
        ("XInputPowerOffController", 103, "ws_power_off_controller", 4),
        ("XInputGetCapabilitiesEx", 108, "ws_get_capabilities_ex", 16),
    ];
    if target.ends_with("msvc") {
        for (name, ord, internal, args) in ordinals {
            let sym = if x86 { format!("_{internal}@{args}") } else { internal.to_string() };
            println!("cargo:rustc-cdylib-link-arg=/EXPORT:{name}={sym},@{ord},NONAME");
        }
    } else {
        // MinGW: write a small .def with the ordinals and hand it to ld.
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ordinals.def");
        let mut def = String::from("EXPORTS\n");
        for (name, ord, internal, args) in ordinals {
            let sym = if x86 { format!("{internal}@{args}") } else { internal.to_string() };
            def += &format!("    {name}={sym} @{ord} NONAME\n");
        }
        std::fs::write(&out, def).unwrap();
        println!("cargo:rustc-cdylib-link-arg={}", out.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
}
