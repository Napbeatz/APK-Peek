fn main() {
    let b = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    print!("{}", apkpeek_core::debug_xml(&b));
}
