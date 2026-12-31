// Puts assets/icon.ico into the Windows program. The linkers of MSVC and LLVM
// take a `.res` file as it is, so no resource compiler is needed; with the GNU
// linker the program gets no icon of its own (its window still has one).
use std::{env, fs, path::Path};

/// One resource: its type and id as numbers, then the data, all 4-byte aligned.
fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    let number = |n: u16| [0xff, 0xff, n as u8, (n >> 8) as u8];
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    out.extend(number(kind));
    out.extend(number(id));
    out.extend([0; 16]); // version, flags, language, characteristics
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let var = |name| env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows"
        || !(var("CARGO_CFG_TARGET_ENV") == "msvc" || ["RUSTC_LINKER", "CARGO_ENCODED_RUSTFLAGS"].iter().any(|n| var(n).contains("rust-lld")))
    {
        return;
    }
    let icon = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let number = |at: usize| u32::from_le_bytes(icon[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut out = Vec::new();
    resource(&mut out, 0, 0, &[]); // the mark of a 32-bit resource file
    let mut group = icon[..6].to_vec();
    for i in 0..count {
        let entry = 6 + 16 * usize::from(i);
        let (size, at) = (number(entry + 8), number(entry + 12));
        resource(&mut out, 3, i + 1, &icon[at..at + size]); // RT_ICON
        group.extend(&icon[entry..entry + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    resource(&mut out, 14, 1, &group); // RT_GROUP_ICON
    let file = Path::new(&var("OUT_DIR")).join("icon.res");
    fs::write(&file, out).expect("icon.res");
    println!("cargo:rustc-link-arg-bins={}", file.display());
}
