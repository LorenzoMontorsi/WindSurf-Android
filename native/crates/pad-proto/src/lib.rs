//! Layout of the file that carries the virtual gamepad state from the
//! Android app to the Windows program.
//!
//! The Android side (`windsurf-core`) maps the file with `mmap(MAP_SHARED)`.
//! The Windows side (`windsurf-xinput`, loaded by the game inside Wine) maps
//! the same file with `CreateFileMappingW`/`MapViewOfFile`; Wine backs that
//! view with a shared mmap of the same Unix file, so both processes see the
//! same memory without any IPC round trip.
//!
//! Every field is a 32-bit atomic, so no locking is needed: a reader may see
//! the sticks of one update and the buttons of the next, which is harmless
//! for a gamepad. `packet` is bumped after each update and becomes the
//! XInput `dwPacketNumber`.

#![no_std]

use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

/// "WSPD"
pub const MAGIC: u32 = 0x5753_5044;
pub const VERSION: u32 = 1;
pub const MAX_PADS: usize = 4;
/// Size of the backing file. One page, larger than `PadShm`.
pub const SHM_SIZE: usize = 4096;

/// XInput button bits (same values as `XINPUT_GAMEPAD_*`).
pub mod buttons {
    pub const DPAD_UP: u32 = 0x0001;
    pub const DPAD_DOWN: u32 = 0x0002;
    pub const DPAD_LEFT: u32 = 0x0004;
    pub const DPAD_RIGHT: u32 = 0x0008;
    pub const START: u32 = 0x0010;
    pub const BACK: u32 = 0x0020;
    pub const LEFT_THUMB: u32 = 0x0040;
    pub const RIGHT_THUMB: u32 = 0x0080;
    pub const LEFT_SHOULDER: u32 = 0x0100;
    pub const RIGHT_SHOULDER: u32 = 0x0200;
    pub const GUIDE: u32 = 0x0400;
    pub const A: u32 = 0x1000;
    pub const B: u32 = 0x2000;
    pub const X: u32 = 0x4000;
    pub const Y: u32 = 0x8000;
}

#[repr(C)]
pub struct PadSlot {
    pub connected: AtomicU32,
    pub packet: AtomicU32,
    pub buttons: AtomicU32,
    /// 0..=255
    pub left_trigger: AtomicU32,
    /// 0..=255
    pub right_trigger: AtomicU32,
    /// -32768..=32767, up is positive (XInput convention)
    pub lx: AtomicI32,
    pub ly: AtomicI32,
    pub rx: AtomicI32,
    pub ry: AtomicI32,
    /// Written by the game through `XInputSetState`, 0..=65535.
    pub rumble_low: AtomicU32,
    pub rumble_high: AtomicU32,
    pub _reserved: [AtomicU32; 5],
}

#[repr(C)]
pub struct PadShm {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub _reserved: [AtomicU32; 6],
    pub pads: [PadSlot; MAX_PADS],
}

const _: () = assert!(core::mem::size_of::<PadShm>() <= SHM_SIZE);

/// A snapshot of one pad, as the app writes it.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct PadState {
    pub connected: bool,
    pub buttons: u32,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

impl PadShm {
    /// # Safety
    /// `ptr` must point to at least `SHM_SIZE` bytes of mapped memory,
    /// aligned to 4 bytes, valid for the lifetime `'a`.
    pub unsafe fn from_ptr<'a>(ptr: *mut u8) -> &'a PadShm {
        &*(ptr as *const PadShm)
    }

    pub fn is_valid(&self) -> bool {
        self.magic.load(Ordering::Acquire) == MAGIC && self.version.load(Ordering::Relaxed) == VERSION
    }

    /// Called by the writer once after creating the file.
    pub fn init(&self) {
        self.version.store(VERSION, Ordering::Relaxed);
        self.magic.store(MAGIC, Ordering::Release);
    }
}

impl PadSlot {
    pub fn write(&self, s: &PadState) {
        self.buttons.store(s.buttons & 0xffff, Ordering::Relaxed);
        self.left_trigger.store(s.left_trigger as u32, Ordering::Relaxed);
        self.right_trigger.store(s.right_trigger as u32, Ordering::Relaxed);
        self.lx.store(s.lx as i32, Ordering::Relaxed);
        self.ly.store(s.ly as i32, Ordering::Relaxed);
        self.rx.store(s.rx as i32, Ordering::Relaxed);
        self.ry.store(s.ry as i32, Ordering::Relaxed);
        self.connected.store(s.connected as u32, Ordering::Relaxed);
        self.packet.fetch_add(1, Ordering::Release);
    }

    /// Returns the state and the packet number.
    pub fn read(&self) -> (PadState, u32) {
        let packet = self.packet.load(Ordering::Acquire);
        let clamp16 = |v: i32| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        let s = PadState {
            connected: self.connected.load(Ordering::Relaxed) != 0,
            buttons: self.buttons.load(Ordering::Relaxed) & 0xffff,
            left_trigger: self.left_trigger.load(Ordering::Relaxed).min(255) as u8,
            right_trigger: self.right_trigger.load(Ordering::Relaxed).min(255) as u8,
            lx: clamp16(self.lx.load(Ordering::Relaxed)),
            ly: clamp16(self.ly.load(Ordering::Relaxed)),
            rx: clamp16(self.rx.load(Ordering::Relaxed)),
            ry: clamp16(self.ry.load(Ordering::Relaxed)),
        };
        (s, packet)
    }

    pub fn set_rumble(&self, low: u16, high: u16) {
        self.rumble_low.store(low as u32, Ordering::Relaxed);
        self.rumble_high.store(high as u32, Ordering::Relaxed);
    }

    pub fn rumble(&self) -> (u16, u16) {
        (
            self.rumble_low.load(Ordering::Relaxed) as u16,
            self.rumble_high.load(Ordering::Relaxed) as u16,
        )
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn roundtrip() {
        let mut buf = std::vec![0u32; SHM_SIZE / 4];
        let shm = unsafe { PadShm::from_ptr(buf.as_mut_ptr() as *mut u8) };
        assert!(!shm.is_valid());
        shm.init();
        assert!(shm.is_valid());
        let s = PadState { connected: true, buttons: buttons::A | buttons::DPAD_UP, left_trigger: 200, right_trigger: 3, lx: -32768, ly: 32767, rx: 5, ry: -5 };
        shm.pads[1].write(&s);
        let (r, p) = shm.pads[1].read();
        assert_eq!(r, s);
        assert_eq!(p, 1);
        assert!(!shm.pads[0].read().0.connected);
        shm.pads[1].set_rumble(1000, 65535);
        assert_eq!(shm.pads[1].rumble(), (1000, 65535));
    }
}
