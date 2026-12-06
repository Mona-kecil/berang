//! The files of a zip archive, by path. Stored and deflated entries only, which is all an EPUB uses.

use std::collections::HashMap;

use miniz_oxide::inflate::decompress_to_vec_with_limit;

/// The largest file read from an archive, so a small archive cannot unpack into all of memory.
const MAX_UNPACKED: usize = 256 << 20;

struct Entry {
    method: u16,
    size: usize,
    unpacked: usize,
    header: usize,
}

pub struct Zip<'a> {
    data: &'a [u8],
    entries: HashMap<String, Entry>,
}

impl<'a> Zip<'a> {
    pub fn new(data: &'a [u8]) -> Option<Self> {
        let mut zip = Zip {
            data,
            entries: HashMap::new(),
        };
        // The end-of-central-directory record is in the last 64 KiB, after the archive comment.
        let base = data.len().saturating_sub(65_557);
        let tail = &data[base..];
        let end = (0..tail.len().checked_sub(22)? + 1)
            .rev()
            .find(|&i| tail[i..i + 4] == [0x50, 0x4B, 0x05, 0x06])?;
        let eocd = base + end;
        let mut at = zip.u32(eocd + 16) as usize;
        let mut count = zip.u16(eocd + 10);
        while count > 0 && at + 46 <= data.len() && zip.u32(at) == 0x0201_4B50 {
            let name_length = zip.u16(at + 28) as usize;
            let extra = zip.u16(at + 30) as usize;
            let comment = zip.u16(at + 32) as usize;
            let name = data.get(at + 46..at + 46 + name_length)?;
            zip.entries.insert(
                String::from_utf8_lossy(name).into_owned(),
                Entry {
                    method: zip.u16(at + 10),
                    size: zip.u32(at + 20) as usize,
                    unpacked: zip.u32(at + 24) as usize,
                    header: zip.u32(at + 42) as usize,
                },
            );
            at += 46 + name_length + extra + comment;
            count -= 1;
        }
        Some(zip)
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.entries.get(path)?;
        if self.u32(e.header) != 0x0403_4B50 {
            return None;
        }
        let start =
            e.header + 30 + self.u16(e.header + 26) as usize + self.u16(e.header + 28) as usize;
        let packed = self.data.get(start..start.checked_add(e.size)?)?;
        match e.method {
            0 => Some(packed.to_vec()),
            8 if e.unpacked == 0 => Some(Vec::new()),
            8 if e.unpacked <= MAX_UNPACKED => {
                let out = decompress_to_vec_with_limit(packed, e.unpacked).ok()?;
                (out.len() == e.unpacked).then_some(out)
            }
            _ => None,
        }
    }

    fn u16(&self, i: usize) -> u16 {
        match self.data.get(i..i + 2) {
            Some(b) => u16::from_le_bytes([b[0], b[1]]),
            None => 0,
        }
    }

    fn u32(&self, i: usize) -> u32 {
        match self.data.get(i..i + 4) {
            Some(b) => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            None => 0,
        }
    }
}
