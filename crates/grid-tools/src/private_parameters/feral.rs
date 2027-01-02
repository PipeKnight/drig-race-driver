//! Feral GRID 1.0 (i386). File offsets in the owner's Mach-O, never virtual
//! addresses. This mapping is valid only for the digest checked by GameImage.
//! It reproduces the existing PC parameter format. Shared literals in the
//! constant pool are selected by bit identity, not claims about Mac code paths.
pub(super) const SHA256: &str = "e49717a8049e84efb8790ef4a7e61a5a49badf57c4fcd96e159bf3ad746ff224";

fn read<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N], String> {
    data.get(offset..offset + N)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| format!("GRID Mac data missing at file offset {offset:#x}"))
}

// CD01 directions 3..44 are contiguous 16-byte vectors. For the first
// three axes use the scalar recipe, including its signed zeroes.
pub(super) fn direction(data: &[u8], index: usize, axis: usize) -> Result<[u8; 4], String> {
    read(data, 0xe47dd0 + (index - 3) * 16 + axis * 4)
}

pub(super) fn word(data: &[u8], address: u32) -> Result<[u8; 4], String> {
    let offset = match address {
        0xcaf888 | 0xe4fc30 | 0xe4fc38 | 0xe4fc3c | 0xe4fc94 | 0xe500c0 | 0xe500c8 | 0xe500d4 => 0x10b491c,
        0xcafa58 => 0xe1b514,
        0xcafbdc => 0xe1bf98,
        0xcafe50 => 0xe1b550,
        0xcb093c => 0xe1bc70,
        0xcb0948 => 0xe1bca0,
        0xcb0f1c => 0xe1c0ec,
        0xcb0f28 => 0xe1bc90,
        0xcb3ba8 | 0xe500ac => 0xe1c020,
        0xcb870c => 0xe1c024,
        0xd1676c => 0xe3d4d0,
        0xd17b10 => 0xe3d5cc,
        0xe4fc2c => 0x10b4918,
        0xe4fc88 | 0xe500a8 => 0xe1b4e8,
        0xe4fc8c => 0x10b499c,
        0xe4fc90 => 0xe3d6b0,
        0xe500a4 => 0xe3d4cc,
        0xe500b0 => 0xe1c18c,
        0xe500b4 => 0xe3d4c0,
        0xe500b8 | 0xe500c4 => 0xe1be70,
        0xe500cc => 0xe1b4f8,
        0xe500d0 => 0xe1bec0,
        0xe51d40 => 0xe1b524,
        0xe85fad => 0xe1af60,
        _ => return Err(format!("unknown GRID Mac parameter {address:#x}")),
    };
    read(data, offset)
}

pub(super) fn mapped(data: &[u8], address: u32, count: usize) -> Result<Vec<u8>, String> {
    match (address, count) {
        (0xe4fc48, 64) => Ok(read::<64>(data, 0x10b4920)?.to_vec()),
        // These five bulk parameters are separate literals in the Mac image.
        (0xe500a4, 20) => {
            let mut out = Vec::with_capacity(20);
            for offset in (0..20).step_by(4) {
                out.extend(word(data, address + offset)?);
            }
            Ok(out)
        }
        (_, 1 | 4) => Ok(word(data, address)?[..count].to_vec()),
        _ => Err(format!("unknown GRID Mac parameter range {address:#x} + {count}")),
    }
}
