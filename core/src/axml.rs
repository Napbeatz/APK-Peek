//! Android binary XML (compiled AndroidManifest.xml and res/*.xml files).

use crate::bytes::Reader;
use crate::value::Value;

#[derive(Debug, Clone)]
pub struct Attr {
    pub name: String,
    /// Android attribute id from the resource map (0 when unknown).
    pub id: u32,
    pub value: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub children: Vec<Element>,
}

impl Element {
    /// Looks up an attribute by its Android id first, then by name.
    pub fn attr(&self, id: u32, name: &str) -> Option<&Value> {
        self.attrs
            .iter()
            .find(|a| id != 0 && a.id == id)
            .or_else(|| self.attrs.iter().find(|a| a.name == name))
            .map(|a| &a.value)
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Element>) {
        out.push(self);
        for c in &self.children {
            c.walk(out);
        }
    }
}

const RES_STRING_POOL: u16 = 0x0001;
const RES_XML: u16 = 0x0003;
const RES_XML_START_ELEMENT: u16 = 0x0102;
const RES_XML_END_ELEMENT: u16 = 0x0103;
const RES_XML_RESOURCE_MAP: u16 = 0x0180;

/// Parses a compiled XML document and returns its root element.
pub fn parse(data: &[u8]) -> Option<Element> {
    let mut r = Reader::new(data);
    if r.u16()? != RES_XML {
        return None;
    }
    let header = r.u16()? as usize;
    let total = (r.u32()? as usize).min(data.len());
    let mut pos = header;
    let mut strings = Vec::new();
    let mut ids: Vec<u32> = Vec::new();
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;

    while pos + 8 <= total {
        let mut c = Reader::at(data, pos);
        let typ = c.u16()?;
        let hsize = c.u16()? as usize;
        let size = c.u32()? as usize;
        if size < 8 || pos + size > total {
            break;
        }
        let chunk = &data[pos..pos + size];
        match typ {
            RES_STRING_POOL => strings = string_pool(chunk).unwrap_or_default(),
            RES_XML_RESOURCE_MAP => {
                let mut m = Reader::at(chunk, hsize);
                while let Some(v) = m.u32() {
                    ids.push(v);
                }
            }
            RES_XML_START_ELEMENT => {
                let mut e = Reader::at(chunk, hsize);
                let _ns = e.u32()?;
                let name = e.u32()?;
                let attr_start = e.u16()? as usize;
                let attr_size = e.u16()? as usize;
                let count = e.u16()? as usize;
                let mut el = Element { name: get(&strings, name), ..Default::default() };
                let base = hsize + attr_start;
                for i in 0..count.min(512) {
                    let mut a = Reader::at(chunk, base + i * attr_size.max(20));
                    let _ans = a.u32()?;
                    let aname = a.u32()?;
                    let raw = a.u32()?;
                    let _vsize = a.u16()?;
                    let _res0 = a.u8()?;
                    let dtype = a.u8()?;
                    let dval = a.u32()?;
                    let value = if dtype == 0x03 {
                        Value::Str(get(&strings, dval))
                    } else if raw != u32::MAX && dtype == 0 {
                        Value::Str(get(&strings, raw))
                    } else {
                        Value::from_typed(dtype, dval)
                    };
                    let id = ids.get(aname as usize).copied().unwrap_or(0);
                    el.attrs.push(Attr { name: get(&strings, aname), id, value });
                }
                if stack.len() > 256 {
                    return None;
                }
                stack.push(el);
            }
            RES_XML_END_ELEMENT => {
                if let Some(el) = stack.pop() {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(el),
                        None => {
                            root.get_or_insert(el);
                        }
                    }
                }
            }
            _ => {}
        }
        pos += size;
    }
    // Unbalanced documents: close whatever is still open.
    while let Some(el) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.children.push(el),
            None => {
                root.get_or_insert(el);
            }
        }
    }
    root
}

fn get(strings: &[String], i: u32) -> String {
    strings.get(i as usize).cloned().unwrap_or_default()
}

/// Reads a ResStringPool chunk (UTF-8 or UTF-16).
pub fn string_pool(chunk: &[u8]) -> Option<Vec<String>> {
    let mut r = Reader::at(chunk, 8);
    let count = r.u32()? as usize;
    let _styles = r.u32()?;
    let flags = r.u32()?;
    let strings_start = r.u32()? as usize;
    let _styles_start = r.u32()?;
    let utf8 = flags & 0x100 != 0;
    let hsize = u16::from_le_bytes([*chunk.get(2)?, *chunk.get(3)?]) as usize;
    let count = count.min(chunk.len() / 4);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = Reader::at(chunk, hsize + i * 4).u32()? as usize;
        let p = strings_start + off;
        out.push(if utf8 { read_utf8(chunk, p) } else { read_utf16(chunk, p) }.unwrap_or_default());
    }
    Some(out)
}

fn read_utf8(d: &[u8], mut p: usize) -> Option<String> {
    // UTF-16 length, then UTF-8 byte length (each 1 or 2 bytes).
    let skip = |d: &[u8], p: &mut usize| -> Option<usize> {
        let a = *d.get(*p)? as usize;
        *p += 1;
        if a & 0x80 != 0 {
            let b = *d.get(*p)? as usize;
            *p += 1;
            Some(((a & 0x7f) << 8) | b)
        } else {
            Some(a)
        }
    };
    skip(d, &mut p)?;
    let len = skip(d, &mut p)?;
    let bytes = d.get(p..p + len)?;
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn read_utf16(d: &[u8], mut p: usize) -> Option<String> {
    let mut len = u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]) as usize;
    p += 2;
    if len & 0x8000 != 0 {
        let lo = u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]) as usize;
        len = ((len & 0x7fff) << 16) | lo;
        p += 2;
    }
    let bytes = d.get(p..p + len * 2)?;
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&units))
}
