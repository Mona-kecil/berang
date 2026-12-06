use anyhow::Result;
use std::path::Path;

/// A 16-bit mono WAV at 24 kHz, written as `berang-say`'s `writeWAV` does.
pub fn write_wav(samples: &[f32], path: &Path) -> Result<()> {
    let rate: u32 = 24_000;
    let mut d = Vec::with_capacity(44 + samples.len() * 2);
    d.extend(b"RIFF");
    d.extend((36 + samples.len() as u32 * 2).to_le_bytes());
    d.extend(b"WAVEfmt ");
    d.extend(16u32.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(rate.to_le_bytes());
    d.extend((rate * 2).to_le_bytes());
    d.extend(2u16.to_le_bytes());
    d.extend(16u16.to_le_bytes());
    d.extend(b"data");
    d.extend((samples.len() as u32 * 2).to_le_bytes());
    for s in samples {
        d.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, d)?;
    Ok(())
}
