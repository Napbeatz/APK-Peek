// Prints package details as JSON and writes the icon next to the file.
fn main() {
    for arg in std::env::args().skip(1) {
        let path = std::path::Path::new(&arg);
        let t = std::time::Instant::now();
        match apkpeek_core::Package::open_path(path) {
            Ok(mut p) => {
                println!("{}", serde_json::to_string_pretty(&p.info()).unwrap());
                for s in [256u32, 32] {
                    match p.icon_with(s, std::env::var("XML").is_ok()) {
                        Some(i) => { std::fs::write(format!("{arg}.{s}.png"), i.png()).unwrap(); }
                        None => println!("no icon"),
                    }
                }
                println!("time {:?}", t.elapsed());
            }
            Err(e) => println!("{arg}: {e}"),
        }
    }
}
