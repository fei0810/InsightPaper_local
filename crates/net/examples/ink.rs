//! What is taken of a signature on a photograph (`wisp_core::ink`), as a picture on white to look at:
//!
//!     cargo run --release -p wisp_net --example ink -- <folder to write in> a.jpg b.png …
//!
//! The phone apps do the same to what their cameras take, in Swift and in Kotlin.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((folder, files)) = args.split_first().filter(|(_, files)| !files.is_empty()) else { return println!("usage: ink <folder> <picture>…") };
    std::fs::create_dir_all(folder).expect("the folder to write in");
    for file in files {
        let picture = match image::open(file) { Ok(picture) => picture.to_luma8(), Err(err) => { println!("{file}: {err}"); continue } };
        let from = std::time::Instant::now();
        match wisp_core::ink::taken(picture.as_raw(), picture.width() as usize, picture.height() as usize, false) {
            Ok(ink) => {
                let (w, h) = ink.size();
                let shown = image::GrayImage::from_raw(w, h, ink.mask().iter().map(|ink| 255 - ink).collect()).expect("its own size");
                let path = std::path::Path::new(folder).join(format!("{}.png", std::path::Path::new(file).file_stem().unwrap_or_default().to_string_lossy()));
                shown.save(&path).expect("written");
                println!("{file}: {w} x {h} in {} ms", from.elapsed().as_millis());
            }
            Err(err) => println!("{file}: {err}"),
        }
    }
}
