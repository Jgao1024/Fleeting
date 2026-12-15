//! 生成 `assets/icon.ico`（内嵌多尺寸 PNG）。运行：`cargo run -p fleeting-app --example gen_icon`

use std::io::Write;

fn png_bytes(size: u32) -> Vec<u8> {
    let rgba = fleeting_app::brand::render(size, 0);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().expect("png header");
        w.write_image_data(&rgba).expect("png data");
    }
    out
}

fn main() {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|s| png_bytes(*s)).collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(img.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in &images {
        ico.extend_from_slice(img);
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon.ico");
    std::fs::File::create(&path)
        .and_then(|mut f| f.write_all(&ico))
        .expect("write ico");
    println!("已写入 {} ({} 字节)", path.display(), ico.len());
}
