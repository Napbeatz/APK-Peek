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

/// A bundle reads the same whether its APK is stored (read in place) or compressed (unpacked first).
#[test]
fn stored_and_compressed_bundles_match() {
    let Ok(dir) = std::env::var("APKPEEK_SAMPLES") else { return };
    let Some(apk) = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "apk")) else { return };
    let bytes = std::fs::read(&apk).unwrap();
    let alone = apkpeek_core::Package::open_path(&apk).expect("opens").info();
    for method in [zip::CompressionMethod::Stored, zip::CompressionMethod::Deflated] {
        let path = std::env::temp_dir().join(format!("apkpeek-{}-{method:?}.apks", std::process::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default().compression_method(method);
        z.start_file("toc.pb", opts).unwrap();
        std::io::Write::write_all(&mut z, b"x").unwrap();
        z.start_file("base.apk", opts).unwrap();
        std::io::Write::write_all(&mut z, &bytes).unwrap();
        z.finish().unwrap();
        let mut pkg = apkpeek_core::Package::open_path(&path).expect("bundle opens");
        let info = pkg.info();
        assert_eq!((&info.package, info.version_code, &info.signer), (&alone.package, alone.version_code, &alone.signer));
        assert!(pkg.icon(64).is_some());
        drop(pkg);
        // Cut short in the middle of the APK: must fail quietly.
        let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.set_len(bytes.len() as u64 / 2).unwrap();
        assert!(apkpeek_core::Package::open_path(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}

/// Bundles made by Google's bundletool keep their APKs in a folder; a big
/// compressed split is skipped, but its CPU is still reported.
#[test]
fn bundletool_layout_and_big_splits() {
    let Ok(dir) = std::env::var("APKPEEK_SAMPLES") else { return };
    let Some(apk) = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "apk")) else { return };
    let bytes = std::fs::read(&apk).unwrap();
    let alone = apkpeek_core::Package::open_path(&apk).unwrap().info();
    let deflated = zip::write::SimpleFileOptions::default();
    let stored = deflated.compression_method(zip::CompressionMethod::Stored);
    for folder in ["splits/base-master.apk", "standalones/standalone-arm64_v8a.apk"] {
        let mut out = Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut out);
        for (n, o, d) in [("toc.pb", deflated, &b"x"[..]), (folder, stored, &bytes), ("splits/base-riscv.txt", deflated, b"x")] {
            z.start_file(n, o).unwrap();
            std::io::Write::write_all(&mut z, d).unwrap();
        }
        if folder.starts_with("splits") {
            z.start_file("splits/base-x86_64.apk", deflated).unwrap();
            std::io::copy(&mut std::io::Read::take(std::io::repeat(0), 200 << 20), &mut z).unwrap();
        }
        z.finish().unwrap();
        let data = out.into_inner();
        let n = data.len() as u64;
        let mut pkg = apkpeek_core::Package::open(Box::new(Cursor::new(data)), n).expect(folder);
        let i = pkg.info();
        assert_eq!((&i.package, &i.signer), (&alone.package, &alone.signer));
        assert!(pkg.icon(64).is_some());
        if folder.starts_with("splits") {
            assert_eq!(i.splits, ["base-x86_64"]);
            assert!(i.abis.iter().any(|a| a == "x86_64"));
        }
    }
}
