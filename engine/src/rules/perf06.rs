//! FXServer warns above 16 MiB and adds "Oversized assets can and WILL lead to streaming issues" above 48 MiB. Header
//! as read by fivem `ResourceStreamComponent.cpp:299-333` and `:403-456` (master `9ca335d`).

use std::path::PathBuf;

use crate::{Finding, Severity, SourceFile};

const MIB: u64 = 1024 * 1024;

pub fn check(resource: &str, file: &SourceFile, header: &[u8; 16], out: &mut Vec<Finding>) {
    let word = |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
    let (virt, phys) = match word(0) {
        0x3743_5352 | 0x3843_5352 => (word(8), word(12)), // RSC7, RSC8
        0x0543_5352 => (word(8), word(4)),                // RSC\x05 keeps the physical pages in the version field
        _ => return,
    };
    let size = size(phys).max(size(virt));
    let (severity, key) = match size {
        s if s > 48 * MIB => (Severity::Medium, "perf06.oversized"),
        s if s > 16 * MIB => (Severity::Low, "perf06.large"),
        _ => return,
    };
    out.push(Finding { rule: "PERF-06", severity, resource: resource.into(), dir: PathBuf::new(), file: file.path.clone(), line: 0, detail: key.into(), certain: true, entry: None, path: Vec::new(), start: 0, snippet: String::new() });
}

/// `ConvertRSC7Size`: page counts per size class in the flag bits, times a base size.
fn size(flags: u32) -> u64 {
    let bits = |shift: u32, mask: u32| u64::from((flags >> shift) & mask);
    let pages = bits(27, 1) + (bits(26, 1) << 1) + (bits(25, 1) << 2) + (bits(24, 1) << 3) + (bits(17, 0x7F) << 4)
        + (bits(11, 0x3F) << 5) + (bits(7, 0xF) << 6) + (bits(5, 0x3) << 7) + (bits(4, 1) << 8);
    (0x200u64 << bits(0, 0xF)) * pages
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(magic: &[u8; 4], version: u32, virt: u32, phys: u32) -> [u8; 16] {
        let mut h = [0u8; 16];
        h[..4].copy_from_slice(magic);
        h[4..8].copy_from_slice(&version.to_le_bytes());
        h[8..12].copy_from_slice(&virt.to_le_bytes());
        h[12..].copy_from_slice(&phys.to_le_bytes());
        h
    }

    #[test]
    fn sizes_follow_fxserver() {
        assert_eq!(size(14 | (1 << 17)), 128 * MIB);
        assert_eq!(size(10 | (1 << 27)), 512 << 10);
        let file = SourceFile { path: "stream/a.ytd".into(), server: false, client: true, script: false, encrypted: false };
        let mut out = Vec::new();
        check("r", &file, &header(b"RSC7", 13, 0, 13 | (1 << 24)), &mut out);
        check("r", &file, &header(b"RSC7", 13, 14 | (1 << 17), 0), &mut out);
        check("r", &file, &header(b"RSC\x05", 13 | (1 << 24), 0, 0), &mut out);
        check("r", &file, &header(b"RSC7", 13, 12 | (1 << 27), 12 | (1 << 27)), &mut out);
        check("r", &file, &header(b"<?xm", 0, u32::MAX, u32::MAX), &mut out);
        let keys: Vec<_> = out.iter().map(|f| f.detail.as_str()).collect();
        assert_eq!(keys, ["perf06.large", "perf06.oversized", "perf06.large"]);
    }
}
