//! Android's binary XML (the compiled AndroidManifest.xml) and its string pool.
//!
//! The packed APK must not clash with WindSurf or with other packed games: it gets its own
//! package name, and every name derived from the old one (provider authorities, permissions)
//! follows. Class names (activities, ...) keep pointing at the app's code.

use anyhow::{bail, Context, Result};
use std::collections::HashSet;

const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

const UTF8_FLAG: u32 = 1 << 8;

const ATTR_LABEL: u32 = 0x0101_0001;
const ATTR_NAME: u32 = 0x0101_0003;
const ATTR_TARGET_ACTIVITY: u32 = 0x0101_0202;

const TYPE_STRING: u8 = 0x03;

pub fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// A string pool chunk (`ResStringPool_header`), without styles.
pub struct StringPool {
    pub strings: Vec<String>,
    pub utf8: bool,
}

impl StringPool {
    /// Parses the chunk at the start of `b`.
    pub fn parse(b: &[u8]) -> Result<Self> {
        if u16_at(b, 0) != RES_STRING_POOL_TYPE {
            bail!("expected a string pool");
        }
        let count = u32_at(b, 8) as usize;
        let flags = u32_at(b, 16);
        let strings_start = u32_at(b, 20) as usize;
        let header = u16_at(b, 2) as usize;
        let utf8 = flags & UTF8_FLAG != 0;
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let mut p = strings_start + u32_at(b, header + 4 * i) as usize;
            if utf8 {
                // UTF-16 length, then UTF-8 length, each 1 or 2 bytes
                p += if b[p] & 0x80 != 0 { 2 } else { 1 };
                let len = if b[p] & 0x80 != 0 {
                    let l = (((b[p] & 0x7f) as usize) << 8) | b[p + 1] as usize;
                    p += 2;
                    l
                } else {
                    let l = b[p] as usize;
                    p += 1;
                    l
                };
                strings.push(String::from_utf8_lossy(&b[p..p + len]).into_owned());
            } else {
                let len = if u16_at(b, p) & 0x8000 != 0 {
                    let l = (((u16_at(b, p) & 0x7fff) as usize) << 16) | u16_at(b, p + 2) as usize;
                    p += 4;
                    l
                } else {
                    let l = u16_at(b, p) as usize;
                    p += 2;
                    l
                };
                let units: Vec<u16> = (0..len).map(|k| u16_at(b, p + 2 * k)).collect();
                strings.push(String::from_utf16_lossy(&units));
            }
        }
        Ok(Self { strings, utf8 })
    }

    /// Serializes the pool as a chunk (no styles, not sorted).
    pub fn to_chunk(&self) -> Vec<u8> {
        let mut data = Vec::new();
        let mut offsets = Vec::with_capacity(self.strings.len());
        for s in &self.strings {
            offsets.push(data.len() as u32);
            if self.utf8 {
                let u16len = s.encode_utf16().count();
                let bytes = s.as_bytes();
                for len in [u16len, bytes.len()] {
                    if len > 0x7f {
                        data.push(0x80 | (len >> 8) as u8);
                        data.push(len as u8);
                    } else {
                        data.push(len as u8);
                    }
                }
                data.extend_from_slice(bytes);
                data.push(0);
            } else {
                let units: Vec<u16> = s.encode_utf16().collect();
                if units.len() > 0x7fff {
                    data.extend_from_slice(&(0x8000 | (units.len() >> 16) as u16).to_le_bytes());
                    data.extend_from_slice(&(units.len() as u16).to_le_bytes());
                } else {
                    data.extend_from_slice(&(units.len() as u16).to_le_bytes());
                }
                for u in units {
                    data.extend_from_slice(&u.to_le_bytes());
                }
                data.extend_from_slice(&[0, 0]);
            }
        }
        while data.len() % 4 != 0 {
            data.push(0);
        }
        let header = 28usize;
        let strings_start = header + 4 * self.strings.len();
        let size = strings_start + data.len();
        let mut c = Vec::with_capacity(size);
        c.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        c.extend_from_slice(&(header as u16).to_le_bytes());
        c.extend_from_slice(&(size as u32).to_le_bytes());
        c.extend_from_slice(&(self.strings.len() as u32).to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes()); // styles
        c.extend_from_slice(&(if self.utf8 { UTF8_FLAG } else { 0 }).to_le_bytes());
        c.extend_from_slice(&(strings_start as u32).to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes()); // styles start
        for o in offsets {
            c.extend_from_slice(&o.to_le_bytes());
        }
        c.extend_from_slice(&data);
        c
    }
}

/// What [patch_manifest] changed.
pub struct ManifestInfo {
    /// Resource id of the launcher icon (`android:icon` of `<application>`), if any.
    pub icon: Option<u32>,
}

/// Renames the package to `new_package` and sets the app label to `label`.
pub fn patch_manifest(xml: &[u8], new_package: &str, label: &str) -> Result<(Vec<u8>, ManifestInfo)> {
    if xml.len() < 8 || u16_at(xml, 0) != RES_XML_TYPE {
        bail!("AndroidManifest.xml is not binary XML");
    }
    let header = u16_at(xml, 2) as usize;
    let pool_size = u32_at(xml, header + 4) as usize;
    let mut pool = StringPool::parse(&xml[header..header + pool_size]).context("manifest string pool")?;
    if u32_at(xml, header + 12) != 0 {
        bail!("manifest string pool has styles");
    }
    // everything after the pool is kept, with attributes patched in place
    let mut rest = xml[header + pool_size..].to_vec();

    // resource ids of the attribute names
    let mut res_ids: Vec<u32> = Vec::new();
    let mut elements = Vec::new(); // (offset in rest, name)
    let mut p = 0;
    while p + 8 <= rest.len() {
        let ty = u16_at(&rest, p);
        let size = u32_at(&rest, p + 4) as usize;
        if size < 8 {
            bail!("corrupt manifest chunk");
        }
        match ty {
            RES_XML_RESOURCE_MAP_TYPE => {
                let h = u16_at(&rest, p + 2) as usize;
                res_ids = (0..(size - h) / 4).map(|i| u32_at(&rest, p + h + 4 * i)).collect();
            }
            RES_XML_START_ELEMENT_TYPE => {
                let name = pool.strings.get(u32_at(&rest, p + 20) as usize).cloned().unwrap_or_default();
                elements.push((p, name));
            }
            _ => {}
        }
        p += size;
    }
    let attr_id = |name_idx: u32| res_ids.get(name_idx as usize).copied().unwrap_or(0);

    let mut old_package = None;
    let mut icon = None;
    let mut keep: HashSet<u32> = HashSet::new(); // class names
    let mut label_attr = None;
    for (off, name) in &elements {
        let ext = off + 16;
        let attr_start = u16_at(&rest, ext + 8) as usize;
        let attr_size = u16_at(&rest, ext + 10) as usize;
        let attr_count = u16_at(&rest, ext + 12) as usize;
        for i in 0..attr_count {
            let a = ext + attr_start + i * attr_size;
            let name_idx = u32_at(&rest, a + 4);
            let raw = u32_at(&rest, a + 8);
            let data_type = rest[a + 15];
            let data = u32_at(&rest, a + 16);
            let id = attr_id(name_idx);
            match name.as_str() {
                "manifest" if pool.strings.get(name_idx as usize).map(|s| s == "package").unwrap_or(false) => {
                    old_package = pool.strings.get(raw as usize).cloned();
                }
                "application" if id == ATTR_LABEL => label_attr = Some(a),
                "application" if id == 0x0101_0002 => icon = Some(data).filter(|_| data_type == 0x01),
                _ => {}
            }
            let is_component = matches!(
                name.as_str(),
                "application" | "activity" | "activity-alias" | "service" | "receiver" | "provider" | "instrumentation"
            );
            if is_component && (id == ATTR_NAME || id == ATTR_TARGET_ACTIVITY) && raw != u32::MAX {
                keep.insert(raw);
            }
        }
    }
    let old_package = old_package.context("manifest has no package")?;

    let prefix = format!("{old_package}.");
    for (i, s) in pool.strings.iter_mut().enumerate() {
        if keep.contains(&(i as u32)) {
            continue;
        }
        if *s == old_package {
            *s = new_package.to_string();
        } else if let Some(tail) = s.strip_prefix(&prefix) {
            *s = format!("{new_package}.{tail}");
        }
    }

    // label: a plain string instead of @string/app_name
    let label_idx = pool.strings.len() as u32;
    pool.strings.push(label.to_string());
    let a = label_attr.context("<application> has no android:label")?;
    put_u32(&mut rest, a + 8, label_idx);
    rest[a + 15] = TYPE_STRING;
    put_u32(&mut rest, a + 16, label_idx);

    let pool_chunk = pool.to_chunk();
    let mut out = Vec::with_capacity(header + pool_chunk.len() + rest.len());
    out.extend_from_slice(&xml[..header]);
    out.extend_from_slice(&pool_chunk);
    out.extend_from_slice(&rest);
    let total = out.len() as u32;
    put_u32(&mut out, 4, total);
    Ok((out, ManifestInfo { icon }))
}
