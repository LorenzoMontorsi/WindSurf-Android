//! Just enough ZIP to rebuild an APK: read the central directory, copy entries
//! without recompressing them, and write new ones aligned for Android.
//!
//! No ZIP64: Android's package manager does not take APKs over 4 GiB anyway.

use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

pub const STORED: u16 = 0;
pub const DEFLATED: u16 = 8;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub compressed_size: u64,
    pub size: u64,
    /// Where the (compressed) data starts in the file.
    pub data_offset: u64,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Lists the entries of the ZIP file `f`.
pub fn read_entries(f: &mut File) -> Result<Vec<Entry>> {
    let len = f.seek(SeekFrom::End(0))?;
    let tail_len = len.min(22 + 65535);
    f.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0; tail_len as usize];
    f.read_exact(&mut tail)?;
    let eocd = (0..=tail.len().saturating_sub(22))
        .rev()
        .find(|&i| u32_at(&tail, i) == 0x0605_4b50)
        .context("not a ZIP file (no end of central directory)")?;
    let count = u16_at(&tail, eocd + 10) as usize;
    let cd_size = u32_at(&tail, eocd + 12) as u64;
    let cd_offset = u32_at(&tail, eocd + 16) as u64;
    if count == 0xffff || cd_offset == 0xffff_ffff {
        bail!("ZIP64 archives are not supported");
    }

    f.seek(SeekFrom::Start(cd_offset))?;
    let mut cd = vec![0; cd_size as usize];
    f.read_exact(&mut cd)?;
    let mut entries = Vec::with_capacity(count);
    let mut p = 0;
    for _ in 0..count {
        if u32_at(&cd, p) != 0x0201_4b50 {
            bail!("corrupt central directory");
        }
        let name_len = u16_at(&cd, p + 28) as usize;
        let extra_len = u16_at(&cd, p + 30) as usize;
        let comment_len = u16_at(&cd, p + 32) as usize;
        let local = u32_at(&cd, p + 42) as u64;
        let name = String::from_utf8_lossy(&cd[p + 46..p + 46 + name_len]).into_owned();
        let mut e = Entry {
            name,
            method: u16_at(&cd, p + 10),
            crc: u32_at(&cd, p + 16),
            compressed_size: u32_at(&cd, p + 20) as u64,
            size: u32_at(&cd, p + 24) as u64,
            data_offset: 0,
        };
        // the local header can have a different extra field (alignment padding)
        let mut lh = [0u8; 30];
        f.seek(SeekFrom::Start(local))?;
        f.read_exact(&mut lh)?;
        if u32_at(&lh, 0) != 0x0403_4b50 {
            bail!("corrupt local header for {}", e.name);
        }
        e.data_offset = local + 30 + u16_at(&lh, 26) as u64 + u16_at(&lh, 28) as u64;
        entries.push(e);
        p += 46 + name_len + extra_len + comment_len;
    }
    Ok(entries)
}

/// Reads and inflates an entry.
pub fn read_entry(f: &mut File, e: &Entry) -> Result<Vec<u8>> {
    f.seek(SeekFrom::Start(e.data_offset))?;
    let mut raw = vec![0; e.compressed_size as usize];
    f.read_exact(&mut raw)?;
    match e.method {
        STORED => Ok(raw),
        DEFLATED => {
            let mut out = Vec::with_capacity(e.size as usize);
            flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut out)?;
            Ok(out)
        }
        m => bail!("{}: unsupported compression method {m}", e.name),
    }
}

/// Writes a ZIP; [Writer::finish] returns what the APK signer needs.
pub struct Writer {
    out: File,
    pos: u64,
    cd: Vec<u8>,
    count: usize,
}

pub struct Finished {
    pub file: File,
    /// End of the entries: the APK Signing Block goes here.
    pub entries_end: u64,
    pub central_directory: Vec<u8>,
    pub count: usize,
}

/// DOS date and time of 2008-01-01 00:00, what Android's build tools use.
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = (28 << 9) | (1 << 5) | 1;

impl Writer {
    pub fn new(out: File) -> Self {
        Self { out, pos: 0, cd: Vec::new(), count: 0 }
    }

    /// Adds an entry whose data is already in its final (compressed or stored) form.
    /// Stored entries start at a multiple of `align`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_raw(
        &mut self,
        name: &str,
        method: u16,
        crc: u32,
        compressed_size: u64,
        size: u64,
        data: &mut dyn Read,
        align: u64,
    ) -> Result<()> {
        if self.pos > u32::MAX as u64 || compressed_size > u32::MAX as u64 || size > u32::MAX as u64 {
            bail!("the APK would be larger than 4 GiB, which Android cannot install");
        }
        let name_bytes = name.as_bytes();
        // alignment padding goes in an extra field (id 0xd935, as apksigner and zipalign do)
        let mut extra = Vec::new();
        if method == STORED && align > 1 {
            let data_start = self.pos + 30 + name_bytes.len() as u64;
            let mut pad = (align - data_start % align) % align;
            if pad != 0 && pad < 6 {
                pad += align;
            }
            if pad != 0 {
                extra.extend_from_slice(&0xd935u16.to_le_bytes());
                extra.extend_from_slice(&((pad - 4) as u16).to_le_bytes());
                extra.extend_from_slice(&(align as u16).to_le_bytes());
                extra.resize(pad as usize, 0);
            }
        }
        let version: u16 = if method == STORED { 10 } else { 20 };
        let flags: u16 = if name.is_ascii() { 0 } else { 1 << 11 };

        let local_offset = self.pos;
        let mut h = Vec::with_capacity(30 + name_bytes.len() + extra.len());
        h.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        h.extend_from_slice(&version.to_le_bytes());
        h.extend_from_slice(&flags.to_le_bytes());
        h.extend_from_slice(&method.to_le_bytes());
        h.extend_from_slice(&DOS_TIME.to_le_bytes());
        h.extend_from_slice(&DOS_DATE.to_le_bytes());
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&(compressed_size as u32).to_le_bytes());
        h.extend_from_slice(&(size as u32).to_le_bytes());
        h.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        h.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        h.extend_from_slice(name_bytes);
        h.extend_from_slice(&extra);
        self.out.write_all(&h)?;
        self.pos += h.len() as u64;

        let copied = io::copy(&mut data.take(compressed_size), &mut self.out)?;
        if copied != compressed_size {
            bail!("{name}: short read ({copied} of {compressed_size} bytes)");
        }
        self.pos += copied;

        let c = &mut self.cd;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&version.to_le_bytes()); // made by
        c.extend_from_slice(&version.to_le_bytes()); // needed
        c.extend_from_slice(&flags.to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&DOS_TIME.to_le_bytes());
        c.extend_from_slice(&DOS_DATE.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&(compressed_size as u32).to_le_bytes());
        c.extend_from_slice(&(size as u32).to_le_bytes());
        c.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes()); // extra
        c.extend_from_slice(&0u16.to_le_bytes()); // comment
        c.extend_from_slice(&0u16.to_le_bytes()); // disk
        c.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        c.extend_from_slice(&(local_offset as u32).to_le_bytes());
        c.extend_from_slice(name_bytes);
        self.count += 1;
        Ok(())
    }

    /// Adds `data`, deflated or stored.
    pub fn add_bytes(&mut self, name: &str, data: &[u8], deflate: bool) -> Result<()> {
        let crc = crc32fast::hash(data);
        if deflate {
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            enc.write_all(data)?;
            let z = enc.finish()?;
            self.add_raw(name, DEFLATED, crc, z.len() as u64, data.len() as u64, &mut &z[..], 4)
        } else {
            self.add_raw(name, STORED, crc, data.len() as u64, data.len() as u64, &mut &data[..], 4)
        }
    }

    pub fn finish(mut self) -> Result<Finished> {
        self.out.flush()?;
        Ok(Finished { file: self.out, entries_end: self.pos, central_directory: self.cd, count: self.count })
    }
}

/// End of central directory record.
pub fn eocd(count: usize, cd_size: u64, cd_offset: u64) -> Result<Vec<u8>> {
    if count > 0xfffe || cd_offset > u32::MAX as u64 {
        bail!("the APK would be larger than 4 GiB, which Android cannot install");
    }
    let mut e = Vec::with_capacity(22);
    e.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    e.extend_from_slice(&0u16.to_le_bytes());
    e.extend_from_slice(&0u16.to_le_bytes());
    e.extend_from_slice(&(count as u16).to_le_bytes());
    e.extend_from_slice(&(count as u16).to_le_bytes());
    e.extend_from_slice(&(cd_size as u32).to_le_bytes());
    e.extend_from_slice(&(cd_offset as u32).to_le_bytes());
    e.extend_from_slice(&0u16.to_le_bytes());
    Ok(e)
}
