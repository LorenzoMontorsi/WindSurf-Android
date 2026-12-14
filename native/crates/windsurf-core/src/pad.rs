//! Writer side of the virtual gamepad shared memory.

use std::fs::OpenOptions;
use std::io;
use std::path::Path;
use std::sync::Mutex;

use memmap2::MmapMut;
use pad_proto::{PadShm, PadState, MAX_PADS, SHM_SIZE};

pub struct PadWriter {
    map: MmapMut,
}

impl PadWriter {
    /// Creates (or reuses) the backing file and marks it valid.
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        file.set_len(SHM_SIZE as u64)?;
        // SAFETY: the file is ours and stays SHM_SIZE long; concurrent
        // access from the Windows side only goes through atomics.
        let map = unsafe { MmapMut::map_mut(&file)? };
        let w = PadWriter { map };
        w.shm().init();
        for slot in &w.shm().pads {
            slot.write(&PadState::default());
            slot.set_rumble(0, 0);
        }
        Ok(w)
    }

    fn shm(&self) -> &PadShm {
        // SAFETY: the map is SHM_SIZE bytes and page aligned.
        unsafe { PadShm::from_ptr(self.map.as_ptr() as *mut u8) }
    }

    pub fn set(&self, index: usize, state: &PadState) {
        if index < MAX_PADS {
            self.shm().pads[index].write(state);
        }
    }

    pub fn rumble(&self, index: usize) -> (u16, u16) {
        if index < MAX_PADS { self.shm().pads[index].rumble() } else { (0, 0) }
    }
}

pub static PAD: Mutex<Option<PadWriter>> = Mutex::new(None);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_file() {
        let path = std::env::temp_dir().join(format!("wspad-{}.shm", std::process::id()));
        let w = PadWriter::open(&path).unwrap();
        let s = PadState { connected: true, buttons: 0x1000, lx: 100, ..Default::default() };
        w.set(0, &s);
        // a second, independent mapping sees the same state
        let file = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let mut map2 = unsafe { MmapMut::map_mut(&file).unwrap() };
        let shm2 = unsafe { PadShm::from_ptr(map2.as_mut_ptr()) };
        assert!(shm2.is_valid());
        assert_eq!(shm2.pads[0].read().0, s);
        shm2.pads[0].set_rumble(7, 9);
        assert_eq!(w.rumble(0), (7, 9));
        drop(w);
        drop(map2);
        drop(file);
        let _ = std::fs::remove_file(&path);
    }
}
