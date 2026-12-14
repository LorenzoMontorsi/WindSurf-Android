//! Unpacks a runtime archive with the same code the app uses:
//! `cargo run --release -p windsurf-core --example extract -- runtime.tar.zst dest/`
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: extract <archive.tar.zst> <dest>");
        std::process::exit(2);
    }
    let f = std::io::BufReader::new(std::fs::File::open(&args[1]).expect("open archive"));
    let t = std::time::Instant::now();
    let n = windsurf_core::extract::extract_tar_zst(f, std::path::Path::new(&args[2]), |_| {}).expect("extract");
    println!("{n} entries in {:.1}s", t.elapsed().as_secs_f32());
}
