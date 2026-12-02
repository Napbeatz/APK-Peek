//! Signer certificate details (v1 JAR signature and the v2/v3 APK Signing Block).
//!
//! We read who signed the package; we do not verify the signature itself.
//! Comparing the signer of two versions is what tells a user whether a file
//! comes from the same publisher.

use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Signer {
    pub schemes: Vec<String>,
    pub sha256: String,
    pub subject: String,
    pub common_name: String,
    pub organization: String,
    pub issuer: String,
    pub valid_from: String,
    pub valid_to: String,
    pub debug: bool,
}

pub fn from_cert(der: &[u8], schemes: Vec<String>) -> Option<Signer> {
    let hash = Sha256::digest(der);
    let sha256 = hash.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
    let (cert, _) = der_item(der)?; // Certificate
    let (tbs, _) = der_item(cert.content)?; // TBSCertificate
    let mut items = Vec::new();
    let mut rest = tbs.content;
    while let Some((it, r)) = der_item(rest) {
        items.push(it);
        rest = r;
    }
    // Optional explicit [0] version comes first.
    let off = usize::from(items.first().map(|i| i.tag == 0xa0).unwrap_or(false));
    let issuer = items.get(off + 2).map(|n| name(n.content)).unwrap_or_default();
    let validity = items.get(off + 3);
    let subject_item = items.get(off + 4)?;
    let fields = name_fields(subject_item.content);
    let get = |oid: &[u8]| fields.iter().find(|(o, _)| o.as_slice() == oid).map(|(_, v)| v.clone()).unwrap_or_default();
    let (valid_from, valid_to) = validity
        .and_then(|v| {
            let (a, r) = der_item(v.content)?;
            let (b, _) = der_item(r)?;
            Some((time(a), time(b)))
        })
        .unwrap_or_default();
    let subject = name(subject_item.content);
    let common_name = get(&[0x55, 0x04, 0x03]);
    Some(Signer {
        debug: common_name == "Android Debug",
        schemes,
        sha256,
        subject,
        common_name,
        organization: get(&[0x55, 0x04, 0x0a]),
        issuer,
        valid_from,
        valid_to,
    })
}

/// First certificate in a PKCS#7 SignedData blob (META-INF/*.RSA|DSA|EC).
pub fn pkcs7_cert(der: &[u8]) -> Option<&[u8]> {
    let (ci, _) = der_item(der)?; // ContentInfo
    let (_oid, r) = der_item(ci.content)?;
    let (explicit, _) = der_item(r)?; // [0]
    let (sd, _) = der_item(explicit.content)?; // SignedData
    let mut rest = sd.content;
    while let Some((it, r)) = der_item(rest) {
        if it.tag == 0xa0 {
            let (_, after) = der_item(it.content)?;
            let len = it.content.len() - after.len();
            return Some(&it.content[..len]);
        }
        rest = r;
    }
    None
}

/// First certificate of the first signer in a v2/v3 signature scheme block.
pub fn scheme_cert(value: &[u8]) -> Option<&[u8]> {
    let signers = lp(value)?.0;
    let signer = lp(signers)?.0;
    let signed_data = lp(signer)?.0;
    let (_digests, r) = lp(signed_data)?;
    let certs = lp(r)?.0;
    Some(lp(certs)?.0)
}

/// Pairs (id, value) inside an APK Signing Block.
pub fn block_pairs(block: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    let mut p = 8; // size field at the start
    let end = block.len().saturating_sub(24);
    while p + 12 <= end {
        let len = u64::from_le_bytes(block[p..p + 8].try_into().unwrap_or([0; 8])) as usize;
        if len < 4 || p + 8 + len > end {
            break;
        }
        let id = u32::from_le_bytes(block[p + 8..p + 12].try_into().unwrap_or([0; 4]));
        out.push((id, &block[p + 12..p + 8 + len]));
        p += 8 + len;
    }
    out
}

fn lp(d: &[u8]) -> Option<(&[u8], &[u8])> {
    let n = u32::from_le_bytes(d.get(..4)?.try_into().ok()?) as usize;
    let body = d.get(4..4 + n)?;
    Some((body, &d[4 + n..]))
}

struct Der<'a> {
    tag: u8,
    content: &'a [u8],
}

fn der_item(d: &[u8]) -> Option<(Der<'_>, &[u8])> {
    let tag = *d.first()?;
    let l0 = *d.get(1)? as usize;
    let (len, hdr) = if l0 & 0x80 == 0 {
        (l0, 2)
    } else {
        let n = l0 & 0x7f;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | *d.get(2 + i)? as usize;
        }
        (len, 2 + n)
    };
    let content = d.get(hdr..hdr.checked_add(len)?)?;
    Some((Der { tag, content }, &d[hdr + len..]))
}

fn name_fields(seq: &[u8]) -> Vec<(Vec<u8>, String)> {
    let mut out = Vec::new();
    let mut rest = seq;
    while let Some((set, r)) = der_item(rest) {
        let mut inner = set.content;
        while let Some((atv, r2)) = der_item(inner) {
            if let Some((oid, v)) = der_item(atv.content) {
                if let Some((val, _)) = der_item(v) {
                    let text = match val.tag {
                        0x1e => {
                            let u: Vec<u16> = val.content.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                            String::from_utf16_lossy(&u)
                        }
                        _ => String::from_utf8_lossy(val.content).into_owned(),
                    };
                    out.push((oid.content.to_vec(), text));
                }
            }
            inner = r2;
        }
        rest = r;
    }
    out
}

fn name(seq: &[u8]) -> String {
    name_fields(seq)
        .into_iter()
        .map(|(oid, v)| {
            let k = match oid.as_slice() {
                [0x55, 0x04, 0x03] => "CN",
                [0x55, 0x04, 0x0a] => "O",
                [0x55, 0x04, 0x0b] => "OU",
                [0x55, 0x04, 0x06] => "C",
                [0x55, 0x04, 0x07] => "L",
                [0x55, 0x04, 0x08] => "ST",
                _ => return v,
            };
            format!("{k}={v}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// UTCTime / GeneralizedTime → YYYY-MM-DD.
fn time(t: Der) -> String {
    let s = String::from_utf8_lossy(t.content);
    let (y, rest) = if t.tag == 0x17 {
        let yy: u32 = s.get(0..2).and_then(|v| v.parse().ok()).unwrap_or(0);
        (if yy >= 50 { 1900 + yy } else { 2000 + yy }, s.get(2..).unwrap_or(""))
    } else {
        (s.get(0..4).and_then(|v| v.parse().ok()).unwrap_or(0), s.get(4..).unwrap_or(""))
    };
    format!("{y:04}-{}-{}", rest.get(0..2).unwrap_or("01"), rest.get(2..4).unwrap_or("01"))
}
