//! Tells what kind of Windows file the user opened.

use std::io::{self, Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FileKind {
    Unknown = 0,
    PeI386 = 1,
    PeX86_64 = 2,
    PeArm64 = 3,
    PeOther = 4,
    /// MZ header without a valid PE header: a DOS program.
    Dos = 5,
    /// OLE compound file: Windows Installer package (.msi).
    Msi = 10,
}

const OLE_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

pub fn probe<R: Read + Seek>(mut f: R) -> io::Result<FileKind> {
    let mut head = [0u8; 64];
    let n = read_full(&mut f, &mut head)?;
    if n >= 8 && head[..8] == OLE_MAGIC {
        return Ok(FileKind::Msi);
    }
    if n < 64 || &head[..2] != b"MZ" {
        return Ok(FileKind::Unknown);
    }
    let pe_off = u32::from_le_bytes([head[60], head[61], head[62], head[63]]) as u64;
    if pe_off == 0 || pe_off > 64 * 1024 * 1024 {
        return Ok(FileKind::Dos);
    }
    f.seek(SeekFrom::Start(pe_off))?;
    let mut pe = [0u8; 6];
    if read_full(&mut f, &mut pe)? < 6 || &pe[..4] != b"PE\0\0" {
        return Ok(FileKind::Dos);
    }
    Ok(match u16::from_le_bytes([pe[4], pe[5]]) {
        0x014c => FileKind::PeI386,
        0x8664 => FileKind::PeX86_64,
        0xaa64 => FileKind::PeArm64,
        _ => FileKind::PeOther,
    })
}

fn read_full<R: Read>(f: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut done = 0;
    while done < buf.len() {
        match f.read(&mut buf[done..])? {
            0 => break,
            n => done += n,
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn pe(machine: u16) -> Vec<u8> {
        let mut v = vec![0u8; 0x100];
        v[0] = b'M';
        v[1] = b'Z';
        v[60] = 0x80;
        v[0x80..0x84].copy_from_slice(b"PE\0\0");
        v[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        v
    }

    #[test]
    fn kinds() {
        assert_eq!(probe(Cursor::new(pe(0x14c))).unwrap(), FileKind::PeI386);
        assert_eq!(probe(Cursor::new(pe(0x8664))).unwrap(), FileKind::PeX86_64);
        assert_eq!(probe(Cursor::new(pe(0xaa64))).unwrap(), FileKind::PeArm64);
        let mut msi = OLE_MAGIC.to_vec();
        msi.resize(512, 0);
        assert_eq!(probe(Cursor::new(msi)).unwrap(), FileKind::Msi);
        assert_eq!(probe(Cursor::new(b"hello".to_vec())).unwrap(), FileKind::Unknown);
        let mut dos = pe(0x14c);
        dos[0x80] = b'X';
        assert_eq!(probe(Cursor::new(dos)).unwrap(), FileKind::Dos);
    }
}
