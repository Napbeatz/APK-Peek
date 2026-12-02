//! resources.arsc: maps resource ids (0xPPTTEEEE) to values per configuration.

use std::collections::HashMap;

use crate::axml::string_pool;
use crate::bytes::Reader;
use crate::value::Value;

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub language: String,
    pub density: u16,
    pub night: bool,
    /// Any qualifier we don't rank on (orientation, screen size, region…).
    pub other: bool,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub config: Config,
    pub value: Value,
}

#[derive(Debug, Default)]
pub struct Table {
    entries: HashMap<u32, Vec<Entry>>,
}

const RES_TABLE: u16 = 0x0002;
const RES_STRING_POOL: u16 = 0x0001;
const RES_TABLE_PACKAGE: u16 = 0x0200;
const RES_TABLE_TYPE: u16 = 0x0201;

impl Table {
    pub fn parse(data: &[u8]) -> Option<Table> {
        let mut r = Reader::new(data);
        if r.u16()? != RES_TABLE {
            return None;
        }
        let header = r.u16()? as usize;
        let total = (r.u32()? as usize).min(data.len());
        let mut table = Table::default();
        let mut globals = Vec::new();
        let mut pos = header;
        while pos + 8 <= total {
            let mut c = Reader::at(data, pos);
            let typ = c.u16()?;
            let _h = c.u16()?;
            let size = c.u32()? as usize;
            if size < 8 || pos + size > total {
                break;
            }
            let chunk = &data[pos..pos + size];
            match typ {
                RES_STRING_POOL => globals = string_pool(chunk).unwrap_or_default(),
                RES_TABLE_PACKAGE => table.package(chunk, &globals),
                _ => {}
            }
            pos += size;
        }
        Some(table)
    }

    fn package(&mut self, chunk: &[u8], globals: &[String]) {
        let mut r = Reader::at(chunk, 2);
        let Some(hsize) = r.u16() else { return };
        let mut r = Reader::at(chunk, 8);
        let Some(pkg_id) = r.u32() else { return };
        let mut pos = hsize as usize;
        while pos + 8 <= chunk.len() {
            let mut c = Reader::at(chunk, pos);
            let (Some(typ), Some(_h), Some(size)) = (c.u16(), c.u16(), c.u32()) else { break };
            let size = size as usize;
            if size < 8 || pos + size > chunk.len() {
                break;
            }
            if typ == RES_TABLE_TYPE {
                let _ = self.type_chunk(&chunk[pos..pos + size], pkg_id, globals);
            }
            pos += size;
        }
    }

    fn type_chunk(&mut self, t: &[u8], pkg_id: u32, globals: &[String]) -> Option<()> {
        let mut r = Reader::at(t, 2);
        let hsize = r.u16()? as usize;
        let _size = r.u32()?;
        let type_id = r.u8()? as u32;
        let flags = r.u8()?;
        let _reserved = r.u16()?;
        let count = r.u32()? as usize;
        let entries_start = r.u32()? as usize;
        let config = read_config(t.get(r.pos() + 4..hsize.min(t.len())).unwrap_or(&[]));
        let sparse = flags & 0x01 != 0;
        let off16 = flags & 0x02 != 0;
        let mut o = Reader::at(t, hsize);
        for i in 0..count.min(65536) {
            let (index, offset) = if sparse {
                let idx = o.u16()? as usize;
                let off = o.u16()? as usize * 4;
                (idx, Some(off))
            } else if off16 {
                let v = o.u16()?;
                (i, (v != 0xffff).then_some(v as usize * 4))
            } else {
                let v = o.u32()?;
                (i, (v != u32::MAX).then_some(v as usize))
            };
            let Some(offset) = offset else { continue };
            let Some(value) = read_entry(t, entries_start + offset, globals) else { continue };
            let id = (pkg_id << 24) | (type_id << 16) | index as u32;
            self.entries.entry(id).or_default().push(Entry { config: config.clone(), value });
        }
        Some(())
    }

    pub fn get(&self, id: u32) -> &[Entry] {
        self.entries.get(&id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Follows references until a concrete value, choosing the default config.
    pub fn resolve(&self, v: &Value, lang: &str) -> Value {
        let mut cur = v.clone();
        for _ in 0..8 {
            match cur {
                Value::Ref(id) if id != 0 => {
                    let Some(e) = self.pick_string(id, lang) else { return Value::Null };
                    cur = e.value.clone();
                }
                _ => return cur,
            }
        }
        Value::Null
    }

    /// Best entry for a text/color value: exact language, then default, then anything.
    pub fn pick_string(&self, id: u32, lang: &str) -> Option<&Entry> {
        let list = self.get(id);
        let rank = |e: &Entry| -> i32 {
            let c = &e.config;
            let mut s = 0;
            if !lang.is_empty() && c.language == lang {
                s += 100;
            } else if c.language.is_empty() {
                s += 50;
            } else {
                s -= 100;
            }
            if c.night {
                s -= 20;
            }
            if c.other {
                s -= 5;
            }
            s
        };
        list.iter().max_by_key(|e| rank(e))
    }

    /// Whether a language-specific value exists (to avoid labelling a default as "Arabic").
    pub fn has_language(&self, id: u32, lang: &str) -> bool {
        self.get(id).iter().any(|e| e.config.language == lang)
    }
}

fn read_entry(t: &[u8], at: usize, globals: &[String]) -> Option<Value> {
    let mut e = Reader::at(t, at);
    let size = e.u16()?;
    let flags = e.u16()?;
    if flags & 0x0008 != 0 {
        // Compact entry: type in the high byte of flags, data follows the key.
        let dtype = (flags >> 8) as u8;
        let data = e.u32()?;
        let _ = size;
        return Some(typed(dtype, data, globals));
    }
    let _key = e.u32()?;
    if flags & 0x0001 != 0 {
        return None; // map/bag entries (styles, arrays) are not needed
    }
    let _vsize = e.u16()?;
    let _res0 = e.u8()?;
    let dtype = e.u8()?;
    let data = e.u32()?;
    Some(typed(dtype, data, globals))
}

fn typed(dtype: u8, data: u32, globals: &[String]) -> Value {
    if dtype == 0x03 {
        Value::Str(globals.get(data as usize).cloned().unwrap_or_default())
    } else {
        Value::from_typed(dtype, data)
    }
}

fn read_config(c: &[u8]) -> Config {
    let b = |i: usize| c.get(i).copied().unwrap_or(0);
    let u16at = |i: usize| u16::from_le_bytes([b(i), b(i + 1)]);
    let language = lang_code(b(4), b(5));
    let has = |range: std::ops::Range<usize>| range.into_iter().any(|i| b(i) != 0);
    // Offsets are relative to after the `size` field: mcc(0) mnc(2) lang(4) country(6)
    // orientation(8) touch(9) density(10) … sdk(20) … uiMode(25).
    let ui = b(25);
    Config {
        language,
        density: u16at(10),
        night: ui & 0x30 == 0x20,
        other: has(0..4) || has(6..10) || has(12..20) || b(24) != 0 || has(26..32),
    }
}

fn lang_code(a: u8, b: u8) -> String {
    if a == 0 {
        return String::new();
    }
    if a & 0x80 != 0 {
        // Packed three-letter code.
        let x = ((a as u16) << 8) | b as u16;
        let ch = |n: u16| (b'a' + (n & 0x1f) as u8) as char;
        return [ch(x), ch(x >> 5), ch(x >> 10)].iter().collect();
    }
    [a as char, b as char].iter().collect()
}
