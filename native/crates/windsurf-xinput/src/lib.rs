//! XInput for WindSurf.
//!
//! Wine on Android has no gamepad backend, so this DLL replaces
//! `xinput1_1`…`xinput1_4` and `xinput9_1_0` (it is installed under each
//! name and loaded with `WINEDLLOVERRIDES=...=n,b`). It reads the pads from
//! the shared file the Android app writes (see the `pad-proto` crate). The
//! path comes from the `WINDSURF_PAD` environment variable, as a Windows
//! path (`Z:\data\user\0\...\pad.shm`).
//!
//! Rumble set by the game through `XInputSetState` is written back to the
//! same file, and the app turns it into phone vibration.

#![cfg_attr(not(windows), allow(dead_code))]
// The exports are C entry points: callers pass raw pointers by contract.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

use pad_proto::{PadShm, MAX_PADS};

pub const ERROR_SUCCESS: u32 = 0;
pub const ERROR_BAD_ARGUMENTS: u32 = 160;
pub const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
pub const ERROR_EMPTY: u32 = 4306;

pub const XINPUT_DEVTYPE_GAMEPAD: u8 = 1;
pub const XINPUT_DEVSUBTYPE_GAMEPAD: u8 = 1;
pub const XINPUT_CAPS_FFB_SUPPORTED: u16 = 0x0001;
pub const BATTERY_TYPE_WIRED: u8 = 1;
pub const BATTERY_LEVEL_FULL: u8 = 3;
/// Buttons reported by `XInputGetState`; the Guide button only by the Ex call.
const GUIDE: u16 = 0x0400;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputGamepad {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputState {
    pub packet_number: u32,
    pub gamepad: XInputGamepad,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputVibration {
    pub left_motor_speed: u16,
    pub right_motor_speed: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputCapabilities {
    pub dev_type: u8,
    pub sub_type: u8,
    pub flags: u16,
    pub gamepad: XInputGamepad,
    pub vibration: XInputVibration,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputCapabilitiesEx {
    pub capabilities: XInputCapabilities,
    pub vendor_id: u16,
    pub product_id: u16,
    pub version_number: u16,
    pub unk1: u16,
    pub unk2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XInputBatteryInformation {
    pub battery_type: u8,
    pub battery_level: u8,
}

#[repr(C)]
pub struct XInputKeystroke {
    pub virtual_key: u16,
    pub unicode: u16,
    pub flags: u16,
    pub user_index: u8,
    pub hid_code: u8,
}

static ENABLED: AtomicBool = AtomicBool::new(true);
static SHM: AtomicPtr<u8> = AtomicPtr::new(core::ptr::null_mut());
/// Tick of the last failed attempt to open the shared file.
static LAST_TRY: AtomicU32 = AtomicU32::new(0);

#[cfg(windows)]
mod sys {
    use super::*;
    use pad_proto::SHM_SIZE;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE, PAGE_READWRITE};

    extern "system" {
        fn GetTickCount() -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn pad_path() -> Vec<u16> {
        let name = wide("WINDSURF_PAD");
        let mut buf = vec![0u16; 1024];
        let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n > 0 && n < buf.len() {
            buf.truncate(n);
            buf.push(0);
            buf
        } else {
            wide("C:\\windows\\windsurf-pad.shm")
        }
    }

    /// Maps the shared file read/write so that Wine uses a shared mapping
    /// (a read-only view could be a private copy).
    pub fn open() -> *mut u8 {
        unsafe {
            let path = pad_path();
            let file = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                core::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                return core::ptr::null_mut();
            }
            let mapping = CreateFileMappingW(file, core::ptr::null(), PAGE_READWRITE, 0, SHM_SIZE as u32, core::ptr::null());
            CloseHandle(file);
            if mapping.is_null() {
                return core::ptr::null_mut();
            }
            let view = MapViewOfFile(mapping, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, SHM_SIZE);
            CloseHandle(mapping);
            view.Value as *mut u8
        }
    }

    pub fn ticks() -> u32 {
        unsafe { GetTickCount() }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn open() -> *mut u8 {
        core::ptr::null_mut()
    }
    pub fn ticks() -> u32 {
        0
    }
}

fn shm() -> Option<&'static PadShm> {
    let mut p = SHM.load(Ordering::Acquire);
    if p.is_null() {
        // retry at most every 500 ms if the file is not there yet
        let now = sys::ticks();
        let last = LAST_TRY.load(Ordering::Relaxed);
        if last != 0 && now.wrapping_sub(last) < 500 {
            return None;
        }
        p = sys::open();
        if p.is_null() {
            LAST_TRY.store(now | 1, Ordering::Relaxed);
            return None;
        }
        if let Err(existing) = SHM.compare_exchange(core::ptr::null_mut(), p, Ordering::AcqRel, Ordering::Acquire) {
            p = existing; // another thread won; its view is as good as ours
        }
    }
    // SAFETY: p is a live SHM_SIZE view that is never unmapped.
    let shm = unsafe { PadShm::from_ptr(p) };
    shm.is_valid().then_some(shm)
}

/// Reads one pad. `None` means "not connected".
fn read_pad(index: u32, with_guide: bool) -> Option<XInputState> {
    if index as usize >= MAX_PADS {
        return None;
    }
    let (s, packet) = shm()?.pads[index as usize].read();
    if !s.connected {
        return None;
    }
    let mut state = XInputState { packet_number: packet, gamepad: XInputGamepad::default() };
    if ENABLED.load(Ordering::Relaxed) {
        let mut buttons = s.buttons as u16;
        if !with_guide {
            buttons &= !GUIDE;
        }
        state.gamepad = XInputGamepad {
            buttons,
            left_trigger: s.left_trigger,
            right_trigger: s.right_trigger,
            thumb_lx: s.lx,
            thumb_ly: s.ly,
            thumb_rx: s.rx,
            thumb_ry: s.ry,
        };
    }
    Some(state)
}

fn get_state(index: u32, out: *mut XInputState, with_guide: bool) -> u32 {
    if out.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    match read_pad(index, with_guide) {
        Some(s) => {
            unsafe { out.write(s) };
            ERROR_SUCCESS
        }
        None => ERROR_DEVICE_NOT_CONNECTED,
    }
}

fn caps() -> XInputCapabilities {
    XInputCapabilities {
        dev_type: XINPUT_DEVTYPE_GAMEPAD,
        sub_type: XINPUT_DEVSUBTYPE_GAMEPAD,
        flags: XINPUT_CAPS_FFB_SUPPORTED,
        // every control is present, at full resolution
        gamepad: XInputGamepad {
            buttons: 0xf3ff,
            left_trigger: 0xff,
            right_trigger: 0xff,
            thumb_lx: -64,
            thumb_ly: -64,
            thumb_rx: -64,
            thumb_ry: -64,
        },
        vibration: XInputVibration { left_motor_speed: 0xffff, right_motor_speed: 0xffff },
    }
}

#[no_mangle]
pub extern "system" fn XInputGetState(index: u32, state: *mut XInputState) -> u32 {
    get_state(index, state, false)
}

#[no_mangle]
pub extern "system" fn ws_get_state_ex(index: u32, state: *mut XInputState) -> u32 {
    get_state(index, state, true)
}

#[no_mangle]
pub extern "system" fn XInputSetState(index: u32, vibration: *const XInputVibration) -> u32 {
    if vibration.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    if let Some(shm) = shm() {
        let v = unsafe { vibration.read() };
        let (lo, hi) = if ENABLED.load(Ordering::Relaxed) { (v.left_motor_speed, v.right_motor_speed) } else { (0, 0) };
        shm.pads[index as usize].set_rumble(lo, hi);
    }
    ERROR_SUCCESS
}

#[no_mangle]
pub extern "system" fn XInputGetCapabilities(index: u32, _flags: u32, out: *mut XInputCapabilities) -> u32 {
    if out.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    unsafe { out.write(caps()) };
    ERROR_SUCCESS
}

#[no_mangle]
pub extern "system" fn ws_get_capabilities_ex(_unk: u32, index: u32, _flags: u32, out: *mut XInputCapabilitiesEx) -> u32 {
    if out.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    // report a wired Xbox 360 controller
    let ex = XInputCapabilitiesEx { capabilities: caps(), vendor_id: 0x045e, product_id: 0x028e, version_number: 0x0114, unk1: 0, unk2: 0 };
    unsafe { out.write(ex) };
    ERROR_SUCCESS
}

#[no_mangle]
pub extern "system" fn XInputEnable(enable: i32) {
    ENABLED.store(enable != 0, Ordering::Relaxed);
    if enable == 0 {
        if let Some(shm) = shm() {
            for pad in &shm.pads {
                pad.set_rumble(0, 0);
            }
        }
    }
}

#[no_mangle]
pub extern "system" fn XInputGetBatteryInformation(index: u32, _dev_type: u8, out: *mut XInputBatteryInformation) -> u32 {
    if out.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    unsafe { out.write(XInputBatteryInformation { battery_type: BATTERY_TYPE_WIRED, battery_level: BATTERY_LEVEL_FULL }) };
    ERROR_SUCCESS
}

#[no_mangle]
pub extern "system" fn XInputGetKeystroke(index: u32, _reserved: u32, out: *mut XInputKeystroke) -> u32 {
    if out.is_null() {
        return ERROR_BAD_ARGUMENTS;
    }
    if index != 0xff && read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    ERROR_EMPTY
}

/// xinput1_3 and older. No audio devices.
#[no_mangle]
pub extern "system" fn XInputGetDSoundAudioDeviceGuids(index: u32, render: *mut [u8; 16], capture: *mut [u8; 16]) -> u32 {
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    unsafe {
        if !render.is_null() {
            render.write([0; 16]);
        }
        if !capture.is_null() {
            capture.write([0; 16]);
        }
    }
    ERROR_SUCCESS
}

/// xinput1_4. No audio devices.
#[no_mangle]
pub extern "system" fn XInputGetAudioDeviceIds(index: u32, render: *mut u16, render_count: *mut u32, capture: *mut u16, capture_count: *mut u32) -> u32 {
    if read_pad(index, false).is_none() {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    unsafe {
        if !render.is_null() {
            *render = 0;
        }
        if !render_count.is_null() {
            *render_count = 0;
        }
        if !capture.is_null() {
            *capture = 0;
        }
        if !capture_count.is_null() {
            *capture_count = 0;
        }
    }
    ERROR_SUCCESS
}

#[no_mangle]
pub extern "system" fn ws_wait_for_guide_button(index: u32, _flags: u32, _overlapped: *mut core::ffi::c_void) -> u32 {
    if read_pad(index, false).is_none() { ERROR_DEVICE_NOT_CONNECTED } else { ERROR_SUCCESS }
}

#[no_mangle]
pub extern "system" fn ws_cancel_guide_button_wait(index: u32) -> u32 {
    if read_pad(index, false).is_none() { ERROR_DEVICE_NOT_CONNECTED } else { ERROR_SUCCESS }
}

#[no_mangle]
pub extern "system" fn ws_power_off_controller(index: u32) -> u32 {
    if read_pad(index, false).is_none() { ERROR_DEVICE_NOT_CONNECTED } else { ERROR_SUCCESS }
}
