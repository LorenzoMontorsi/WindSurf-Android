//! Unpacks the runtime archive (`.tar.zst`) into the app's files directory.

use std::cell::Cell;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

/// Counts the compressed bytes consumed, for the progress bar.
struct Counting<'a, R> {
    inner: R,
    done: &'a Cell<u64>,
    last_report: u64,
    report: &'a mut dyn FnMut(u64),
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let done = self.done.get() + n as u64;
        self.done.set(done);
        // report every 1 MiB to keep JNI traffic low
        if done - self.last_report >= 1 << 20 {
            self.last_report = done;
            (self.report)(done);
        }
        Ok(n)
    }
}

/// Extracts a zstd-compressed tar stream into `dest`.
///
/// Permissions (the executable bit matters for `wine` and `wineserver`)
/// and symbolic links are preserved. Entries cannot escape `dest`.
/// `progress` receives the number of compressed bytes read so far.
pub fn extract_tar_zst<R: Read>(input: R, dest: &Path, mut progress: impl FnMut(u64)) -> io::Result<u64> {
    fs::create_dir_all(dest)?;
    let done = Cell::new(0);
    let files = unpack(Counting { inner: input, done: &done, last_report: 0, report: &mut progress }, dest)?;
    progress(done.get());
    Ok(files)
}

fn unpack<R: Read>(counting: R, dest: &Path) -> io::Result<u64> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(counting)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("zstd: {e}")))?;
    let mut archive = tar::Archive::new(decoder);
    archive.set_preserve_permissions(true);
    archive.set_preserve_mtime(false);
    archive.set_overwrite(true);
    let mut files = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.unpack_in(dest)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsafe path in archive: {}", entry.path()?.display()),
            ));
        }
        files += 1;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_archive() -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_bytes);
            let data = b"#!/bin/sh\necho hi\n";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "arm64-v8a/bin/wineserver", &data[..]).unwrap();
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, "share/wine/x.txt", &b"abc"[..]).unwrap();
            b.finish().unwrap();
        }
        ruzstd::encoding::compress_to_vec(&tar_bytes[..], ruzstd::encoding::CompressionLevel::Fastest)
    }

    #[test]
    fn extracts() {
        let dir = std::env::temp_dir().join(format!("wsx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let zst = make_archive();
        let mut last = 0;
        let n = extract_tar_zst(&zst[..], &dir, |p| last = p).unwrap();
        assert_eq!(n, 2);
        assert!(last > 0 && last <= zst.len() as u64);
        assert_eq!(fs::read(dir.join("share/wine/x.txt")).unwrap(), b"abc");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = fs::metadata(dir.join("arm64-v8a/bin/wineserver")).unwrap().permissions().mode();
            assert_eq!(m & 0o111, 0o111);
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
