//! Broken input must fail softly: these parsers also run inside Windows Explorer.

use std::io::Cursor;

fn lcg(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *seed >> 33
}

#[test]
fn garbage_is_not_a_package() {
    for len in [0usize, 1, 22, 100, 4096] {
        let data = vec![0x50u8; len];
        assert!(apkpeek_core::Package::open(Box::new(Cursor::new(data)), len as u64).is_err());
    }
}

#[test]
fn parsers_survive_random_bytes() {
    let mut seed = 42;
    for n in 0..3000 {
        let len = (lcg(&mut seed) % 2048) as usize;
        let mut d: Vec<u8> = (0..len).map(|_| lcg(&mut seed) as u8).collect();
        // Give some inputs a valid-looking chunk header so the parsers go deeper.
        if d.len() > 8 && n % 2 == 0 {
            d[0] = if n % 4 == 0 { 3 } else { 2 };
            d[1] = 0;
            d[2] = 8;
            d[3] = 0;
            let l = (d.len() as u32).to_le_bytes();
            d[4..8].copy_from_slice(&l);
        }
        apkpeek_core::parse_any(&d);
    }
}

/// Real packages from a local folder (not shipped): APKPEEK_SAMPLES=/path cargo test
#[test]
fn samples_and_their_mutations() {
    let Ok(dir) = std::env::var("APKPEEK_SAMPLES") else { return };
    let mut seed = 7;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !["apk", "xapk", "apks", "apkm"].contains(&ext.as_str()) {
            continue;
        }
        let mut pkg = apkpeek_core::Package::open_path(&p).expect("opens");
        let info = pkg.info();
        assert!(!info.package.is_empty(), "{p:?}");
        assert!(pkg.icon(64).is_some(), "icon for {p:?}");
        assert!(pkg.icon_with(64, true).is_some(), "vector icon for {p:?}");
        // Corrupt bytes in the middle and at the end: must not panic.
        let orig = std::fs::read(&p).unwrap();
        for _ in 0..20 {
            let mut d = orig.clone();
            for _ in 0..64 {
                let i = (lcg(&mut seed) as usize) % d.len();
                d[i] ^= lcg(&mut seed) as u8;
            }
            let cut = d.len() - (lcg(&mut seed) as usize % 1024).min(d.len());
            for data in [d.clone(), d[..cut].to_vec()] {
                let n = data.len() as u64;
                if let Ok(mut pkg) = apkpeek_core::Package::open(Box::new(Cursor::new(data)), n) {
                    let _ = pkg.info();
                    let _ = pkg.icon(48);
                }
            }
        }
    }
}
