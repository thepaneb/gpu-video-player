use std::fs::File;
use std::io::Write;
use std::path::Path;

pub fn save_bmp_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    let row_bytes = (w * 3) as usize;
    let pad = (4 - (row_bytes % 4)) % 4;
    let data_size = ((row_bytes + pad) * h as usize) as u32;
    let file_size = 54 + data_size;
    let mut f = File::create(path)?;
    // header
    f.write_all(b"BM")?;
    f.write_all(&file_size.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&54u32.to_le_bytes())?;
    f.write_all(&40u32.to_le_bytes())?;
    f.write_all(&(w as i32).to_le_bytes())?;
    f.write_all(&(h as i32).to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&24u16.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&data_size.to_le_bytes())?;
    f.write_all(&2835i32.to_le_bytes())?;
    f.write_all(&2835i32.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    // pixels bottom-up BGR
    for y in (0..h as usize).rev() {
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            let r = rgba[i];
            let g = rgba[i+1];
            let b = rgba[i+2];
            f.write_all(&[b,g,r])?;
        }
        for _ in 0..pad { f.write_all(&[0u8])?; }
    }
    Ok(())
}
