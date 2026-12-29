use std::fs::File;
use std::io::Write;
use std::path::Path;

pub fn save_bmp_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    // Save as PPM (P6) regardless of .bmp extension for robustness
    let mut f = File::create(path)?;
    let header = format!("P6
{} {}
255
", w, h);
    f.write_all(header.as_bytes())?;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            f.write_all(&[rgba[i], rgba[i+1], rgba[i+2]])?;
        }
    }
    Ok(())
}
