//! Reads resources.arsc, only to find the files behind a resource (the launcher icon).

use crate::axml::{u16_at, u32_at, StringPool};
use anyhow::{bail, Result};

const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_TABLE_TYPE: u16 = 0x0002;
const RES_TABLE_PACKAGE_TYPE: u16 = 0x0200;
const RES_TABLE_TYPE_TYPE: u16 = 0x0201;

const FLAG_SPARSE: u8 = 0x01;
const FLAG_OFFSET16: u8 = 0x02;
const ENTRY_FLAG_COMPLEX: u16 = 0x0001;
const ENTRY_FLAG_COMPACT: u16 = 0x0008;

const TYPE_STRING: u8 = 0x03;

/// Paths (in the APK) of the files for resource `id`, one per configuration.
pub fn file_paths(arsc: &[u8], id: u32) -> Result<Vec<String>> {
    if u16_at(arsc, 0) != RES_TABLE_TYPE {
        bail!("resources.arsc: not a resource table");
    }
    let (pkg_id, type_id, entry_id) = ((id >> 24) as u32, ((id >> 16) & 0xff) as u8, (id & 0xffff) as usize);
    let mut values: Option<StringPool> = None;
    let mut paths = Vec::new();

    let mut p = u16_at(arsc, 2) as usize;
    while p + 8 <= arsc.len() {
        let ty = u16_at(arsc, p);
        let size = u32_at(arsc, p + 4) as usize;
        match ty {
            RES_STRING_POOL_TYPE => values = Some(StringPool::parse(&arsc[p..p + size])?),
            RES_TABLE_PACKAGE_TYPE if u32_at(arsc, p + 8) == pkg_id => {
                let pool = values.as_ref().map(|v| &v.strings);
                let mut q = p + u16_at(arsc, p + 2) as usize;
                while q + 8 <= p + size {
                    let cty = u16_at(arsc, q);
                    let csize = u32_at(arsc, q + 4) as usize;
                    if csize < 8 {
                        break;
                    }
                    if cty == RES_TABLE_TYPE_TYPE && arsc[q + 8] == type_id {
                        if let Some((data_type, data)) = entry_value(&arsc[q..q + csize], entry_id) {
                            if data_type == TYPE_STRING {
                                if let Some(s) = pool.and_then(|s| s.get(data as usize)) {
                                    paths.push(s.clone());
                                }
                            }
                        }
                    }
                    q += csize;
                }
            }
            _ => {}
        }
        if size < 8 {
            break;
        }
        p += size;
    }
    Ok(paths)
}

/// The simple value of entry `index` in a `ResTable_type` chunk.
fn entry_value(c: &[u8], index: usize) -> Option<(u8, u32)> {
    let header = u16_at(c, 2) as usize;
    let flags = c[9];
    let count = u32_at(c, 12) as usize;
    let entries_start = u32_at(c, 16) as usize;
    let offset = if flags & FLAG_SPARSE != 0 {
        (0..count).find_map(|i| {
            let o = header + 4 * i;
            (u16_at(c, o) as usize == index).then(|| u16_at(c, o + 2) as usize * 4)
        })?
    } else if flags & FLAG_OFFSET16 != 0 {
        if index >= count {
            return None;
        }
        let v = u16_at(c, header + 2 * index);
        if v == 0xffff {
            return None;
        }
        v as usize * 4
    } else {
        if index >= count {
            return None;
        }
        let v = u32_at(c, header + 4 * index);
        if v == u32::MAX {
            return None;
        }
        v as usize
    };
    let e = entries_start + offset;
    let entry_flags = u16_at(c, e + 2);
    if entry_flags & ENTRY_FLAG_COMPACT != 0 {
        return Some(((entry_flags >> 8) as u8, u32_at(c, e + 4)));
    }
    if entry_flags & ENTRY_FLAG_COMPLEX != 0 {
        return None;
    }
    let entry_size = u16_at(c, e) as usize;
    let v = e + entry_size; // Res_value: size, res0, dataType, data
    Some((c[v + 3], u32_at(c, v + 4)))
}
