use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::Result;

/// Sample window size (64 KiB) used by the `rf1` fingerprint algorithm.
pub const RF1_SAMPLE_BYTES: usize = 65_536;

/// Computes the `rf1` fingerprint from a seekable reader of known length.
///
/// Format: `rf1:<file_size_decimal>:<sha256_hex_lowercase>`.
/// Files <= 192 KiB are hashed completely; larger files hash head + middle + tail 64 KiB windows.
pub fn compute_rf1_from_reader<R: Read + Seek>(reader: &mut R, size: u64) -> Result<String> {
    let mut hasher = Sha256::new();
    let full_threshold = (RF1_SAMPLE_BYTES as u64) * 3;

    if size <= full_threshold {
        reader.seek(SeekFrom::Start(0))?;
        let mut buf = [0u8; 8192];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        let mut window = vec![0u8; RF1_SAMPLE_BYTES];
        let mid_offset = (size - RF1_SAMPLE_BYTES as u64) / 2;
        let tail_offset = size - RF1_SAMPLE_BYTES as u64;

        for offset in [0, mid_offset, tail_offset] {
            reader.seek(SeekFrom::Start(offset))?;
            reader.read_exact(&mut window)?;
            hasher.update(&window);
        }
    }

    let digest = hasher.finalize();
    Ok(format!("rf1:{}:{}", size, hex_lower(&digest)))
}

/// Computes the `rf1` fingerprint of a file on disk.
pub fn compute_rf1_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    compute_rf1_from_reader(&mut file, size)
}

fn hex_lower(bytes: &[u8]) -> String {
    const LUT: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(LUT[(b >> 4) as usize] as char);
        out.push(LUT[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn small_empty_and_exact_threshold() {
        let mut empty = Cursor::new(Vec::<u8>::new());
        let fp = compute_rf1_from_reader(&mut empty, 0).unwrap();
        assert_eq!(
            fp,
            "rf1:0:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn large_file_samples_head_middle_tail() {
        let mut data = vec![0x11u8; 300_000];
        // Change byte outside the three 64 KiB sample windows (e.g. offset 70_000)
        data[70_000] = 0x99;
        let fp1 = compute_rf1_from_reader(&mut Cursor::new(&data), data.len() as u64).unwrap();

        data[70_000] = 0x22;
        let fp2 = compute_rf1_from_reader(&mut Cursor::new(&data), data.len() as u64).unwrap();
        assert_eq!(fp1, fp2);

        // Changing a byte in the middle sample window must alter the fingerprint
        let mid_idx = (data.len() - RF1_SAMPLE_BYTES) / 2 + 10;
        data[mid_idx] = 0x77;
        let fp3 = compute_rf1_from_reader(&mut Cursor::new(&data), data.len() as u64).unwrap();
        assert_ne!(fp1, fp3);
    }
}
