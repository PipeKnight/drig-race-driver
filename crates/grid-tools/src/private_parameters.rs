//! BP01, DF01 and CD01 from the user's own purchased GRID executable (P5, P6). A
//! port of `tools/extract_body_impact_parameters.py`,
//! `tools/extract_deformation_parameters.py` and
//! `tools/extract_contact_directions.py`. Each supported build has a pinned
//! hash and known addresses. Read-only; no original code is executed.
//! The result stays on the user's machine.

mod feral;
mod nrv2e;

/// SHA-256 of the supported Steam `grid.exe`.
pub const STEAM_SHA256: &str = "dd7b0933abf0d421bec3fa6f123319d3d3cc7221e5ef82b7a1201c3d1979e48f";
/// SHA-256 of the supported GOG `GRID.exe` (offline build 50950840988584044).
const GOG_SHA256: &str = "40350b08351e2968c6bee9bfd4d492fa14f34f643d9433301d8a6538e2996dc4";
// UPX v13 PE32 pack header at 0x3e0: NRV2E LE32, stream immediately
// after its 32-byte header, decoded data starting at image base + first RVA.
const GOG_STREAM: std::ops::Range<usize> = 0x400..0x3a8eb8;
const GOG_DECODED_SIZE: usize = 0xea5649;
const GOG_MAPPED_START: u32 = 0x401000;

const BP01_ADDRESSES: [u32; 6] = [0xe4fc30, 0xcb0f28, 0xcafa58, 0xcb870c, 0xd17b10, 0xcb0f1c];

/// CD01 recipe: the 44 startup sampling directions that C7DAE0 stores at
/// F5E1B0 (docs/CONTACT_DIRECTIONS.md). The initializer only moves scalars, so
/// each x/y/z lane is one `.rdata` word of the Steam file (0 = the zeroed
/// lane); w is always zero. Recovered from the analyzed image once; the Steam
/// code section that holds C7DAE0 is SteamStub-encrypted, its data is not.
const CD01_SOURCES: [[u32; 3]; 44] = [
    [0, 0xcafe50, 0xcb0948],
    [0xcafe50, 0, 0xcaf888],
    [0, 0xcb0948, 0],
    [0xcafe50, 0xcaf888, 0xcafe50],
    [0xcaf888, 0xcafe50, 0],
    [0xcb0948, 0, 0xcafe50],
    [0xd42778, 0xd42774, 0xd4277c],
    [0xd42780, 0xd42770, 0xd4277c],
    [0xd42768, 0xcafe50, 0xd4276c],
    [0xd42780, 0xd42760, 0xd42764],
    [0xd42778, 0xd4275c, 0xd4277c],
    [0xd42758, 0xd42770, 0xd42754],
    [0xd42750, 0xd42774, 0xd4274c],
    [0xd42750, 0xd4275c, 0xd4274c],
    [0xd42758, 0xd42760, 0xd4274c],
    [0xd4273c, 0, 0xd42740],
    [0xd42738, 0xd42744, 0xd42734],
    [0xd42748, 0xd42730, 0xd42734],
    [0xd42724, 0xd42728, 0xd4272c],
    [0xd42738, 0xd42720, 0xd42734],
    [0xd4271c, 0xcafe50, 0xd42718],
    [0xd42710, 0xcafe50, 0xd42714],
    [0xd42708, 0xd4270c, 0xd42718],
    [0xd42748, 0xd42704, 0xd42734],
    [0xd42708, 0xd42700, 0xd42718],
    [0xd42724, 0xd426fc, 0xd4272c],
    [0xd426f4, 0xd426f8, 0],
    [0xd426f4, 0xd426f0, 0],
    [0xd426e8, 0xd426ec, 0],
    [0xd426e4, 0xd426ec, 0],
    [0xd426e0, 0xd426f0, 0xcafe50],
    [0xd426e0, 0xd426f8, 0xcafe50],
    [0xd426e4, 0xd426dc, 0xcafe50],
    [0xd426e8, 0xd426dc, 0xcafe50],
    [0xd426d8, 0xd4270c, 0xd426d4],
    [0xd426cc, 0xd42728, 0xd426d0],
    [0xd426c8, 0, 0xd426d4],
    [0xd426cc, 0xd426fc, 0xd426d0],
    [0xd426d8, 0xd42700, 0xd426d4],
    [0xd426bc, 0, 0xd426c0],
    [0xd426c4, 0xd42730, 0xd426b8],
    [0xd426b4, 0xd42744, 0xd426b8],
    [0xd426b4, 0xd42720, 0xd426b8],
    [0xd426c4, 0xd42704, 0xd426b8],
];

struct Section {
    rva: u32,
    virtual_size: u32,
    raw_size: u32,
    raw_offset: u32,
}

struct Pe<'a> {
    raw: &'a [u8],
    image_base: u64,
    sections: Vec<Section>,
}

fn u16_at(b: &[u8], o: usize) -> Result<u16, String> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("PE read outside file at {o:#x}"))
}

fn u32_at(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("PE read outside file at {o:#x}"))
}

impl<'a> Pe<'a> {
    /// The headers `tools/inspect_installation.py` `inspect_pe` reads.
    fn parse(raw: &'a [u8]) -> Result<Self, String> {
        if raw.get(..2) != Some(b"MZ") {
            return Err("missing DOS signature".into());
        }
        let pe = u32_at(raw, 0x3c)? as usize;
        if raw.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err("missing PE signature".into());
        }
        let count = u16_at(raw, pe + 6)? as usize;
        let optional_size = u16_at(raw, pe + 20)? as usize;
        let optional = pe + 24;
        let magic = u16_at(raw, optional)?;
        if !matches!(magic, 0x10b | 0x20b) || !(1..=96).contains(&count) {
            return Err("unsupported PE optional header or section count".into());
        }
        let image_base = if magic == 0x20b {
            u32_at(raw, optional + 24)? as u64 | ((u32_at(raw, optional + 28)? as u64) << 32)
        } else {
            u32_at(raw, optional + 28)? as u64
        };
        let sections = (0..count)
            .map(|i| {
                let o = optional + optional_size + i * 40;
                Ok(Section {
                    virtual_size: u32_at(raw, o + 8)?,
                    rva: u32_at(raw, o + 12)?,
                    raw_size: u32_at(raw, o + 16)?,
                    raw_offset: u32_at(raw, o + 20)?,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            raw,
            image_base,
            sections,
        })
    }

    fn relative(&self, address: u32, section: &Section) -> i64 {
        address as i64 - self.image_base as i64 - section.rva as i64
    }

    /// BP01 rule: the first section whose file-backed bytes hold all 4 bytes.
    fn file_word(&self, address: u32) -> Result<[u8; 4], String> {
        let (section, relative) = self
            .sections
            .iter()
            .map(|s| (s, self.relative(address, s)))
            .find(|&(s, r)| 0 <= r && r <= s.raw_size as i64 - 4)
            .ok_or_else(|| format!("{address:#x} has no file-backed section"))?;
        let at = section.raw_offset as usize + relative as usize;
        self.raw
            .get(at..at + 4)
            .map(|b| b.try_into().unwrap())
            .ok_or_else(|| format!("{address:#x} is outside the file"))
    }

    /// DF01 rule: the first section whose mapped extent holds `count` bytes;
    /// bytes past the file-backed part are the loader's zero fill.
    fn mapped(&self, address: u32, count: usize) -> Result<Vec<u8>, String> {
        let (section, relative) = self
            .sections
            .iter()
            .map(|s| (s, self.relative(address, s)))
            .find(|&(s, r)| 0 <= r && r <= s.virtual_size.max(s.raw_size) as i64 - count as i64)
            .ok_or_else(|| format!("{address:#x} has no mapped section"))?;
        let available = (section.raw_size as i64 - relative).clamp(0, count as i64) as usize;
        let at = section.raw_offset as usize + relative as usize;
        let mut out = self
            .raw
            .get(at..at + available)
            .ok_or_else(|| format!("{address:#x} is outside the file"))?
            .to_vec();
        out.resize(count, 0);
        Ok(out)
    }
}

enum GameImage<'a> {
    Steam(Pe<'a>),
    Gog(Vec<u8>),
    Feral(&'a [u8]),
}

impl<'a> GameImage<'a> {
    fn open(exe: &'a [u8]) -> Result<Self, String> {
        match hex(&sha256(exe)).as_str() {
            feral::SHA256 => Ok(Self::Feral(exe)),
            STEAM_SHA256 => Ok(Self::Steam(Pe::parse(exe)?)),
            GOG_SHA256 => exe.get(GOG_STREAM)
                .and_then(|stream| nrv2e::decode(stream, GOG_DECODED_SIZE))
                .map(Self::Gog)
                .ok_or_else(|| "could not decode the GOG GRID.exe data".into()),
            _ if exe.starts_with(&[0xce, 0xfa, 0xed, 0xfe]) => Err("unsupported Mac GRID executable (SHA-256 mismatch). Use the verified Feral 1.0 build.".into()),
            _ => Err("unsupported grid.exe (SHA-256 mismatch); BP01/DF01/CD01 require a supported Steam or GOG build".into()),
        }
    }

    fn file_word(&self, address: u32) -> Result<[u8; 4], String> {
        match self {
            Self::Steam(pe) => pe.file_word(address),
            Self::Feral(data) => feral::word(data, address),
            Self::Gog(data) => Ok(Self::gog_data(data, address, 4)?.try_into().unwrap()),
        }
    }

    fn mapped(&self, address: u32, count: usize) -> Result<Vec<u8>, String> {
        match self {
            Self::Steam(pe) => pe.mapped(address, count),
            Self::Feral(data) => feral::mapped(data, address, count),
            Self::Gog(data) => Ok(Self::gog_data(data, address, count)?.to_vec()),
        }
    }

    /// Translate the parameter recipe's Steam addresses to the verified GOG
    /// locations. The sampled .data ranges and all other sources stay put.
    fn gog_data(data: &[u8], address: u32, count: usize) -> Result<&[u8], String> {
        let gog_address = match address {
            0xcafa58 | 0xcafbdc => address - 4,
            0xcb093c | 0xcb0948 => address - 8,
            0xcb0f1c | 0xcb0f28 | 0xcb3ba8 => address - 0x10,
            0xd1676c => address + 0x38,
            0xd17b10 => address + 0x30,
            0xd426b4..=0xd42780 => address + 0x40,
            _ => address,
        };
        let at = (gog_address - GOG_MAPPED_START) as usize;
        data.get(at..at + count)
            .ok_or_else(|| format!("{gog_address:#x} is outside the decoded GOG data"))
    }
}

/// BP01 (28 bytes): six file-backed initial scalars.
pub fn body_impact(exe: &[u8]) -> Result<Vec<u8>, String> {
    let pe = GameImage::open(exe)?;
    let mut out = b"BP01".to_vec();
    for address in BP01_ADDRESSES {
        out.extend(pe.file_word(address)?);
    }
    Ok(out)
}

/// DF01 (252 bytes): the deformation contact limit and bulk parameters.
pub fn deformation(exe: &[u8]) -> Result<Vec<u8>, String> {
    let pe = GameImage::open(exe)?;
    let word = |a| pe.mapped(a, 4);
    let flag = |a| -> Result<Vec<u8>, String> {
        Ok(u32::from(pe.mapped(a, 1)?[0]).to_le_bytes().to_vec())
    };
    let disabled = flag(0xe85fad)?;
    let table = pe.mapped(0xe4fc48, 64)?;
    let scale = word(0xe4fc30)?;
    let mut limit = Vec::new();
    for a in [0xcafbdc, 0xcb093c, 0xe4fc2c, 0xe4fc3c, 0xcb3ba8, 0xe51d40] {
        limit.extend(word(a)?);
    }
    limit.extend([&scale[..], &table, &disabled].concat());
    let mut bulk = Vec::new();
    for a in [0xe4fc2c, 0xe51d40, 0xe500c8, 0xe500d0, 0xe500d4, 0xe500cc] {
        bulk.extend(word(a)?);
    }
    bulk.extend(pe.mapped(0xe500a4, 20)?);
    for a in [0xe4fc88, 0xe4fc90, 0xe4fc94, 0xe4fc8c] {
        bulk.extend(word(a)?);
    }
    bulk.extend(flag(0xe500b8)?);
    for a in [0xe4fc38, 0xe500c0, 0xe500c4, 0xd1676c] {
        bulk.extend(word(a)?);
    }
    bulk.extend([&scale[..], &table, &disabled].concat());
    let out = [&b"DF01"[..], &limit, &bulk].concat();
    if out.len() != 252 {
        return Err("DF01 layout is not 252 bytes".into());
    }
    Ok(out)
}

/// CD01 (712 bytes): the 44 unit body-contact sampling directions.
pub fn contact_directions(exe: &[u8]) -> Result<Vec<u8>, String> {
    let pe = GameImage::open(exe)?;
    let mut out = b"CD01".to_vec();
    out.extend(44u32.to_le_bytes());
    for (index, lanes) in CD01_SOURCES.iter().enumerate() {
        let mut v = [0f32; 3];
        for (axis, (value, &address)) in v.iter_mut().zip(lanes).enumerate() {
            if address != 0 {
                let word = match &pe {
                    GameImage::Feral(data) if index >= 3 => feral::direction(data, index, axis)?,
                    _ => pe.file_word(address)?,
                };
                out.extend(word);
                *value = f32::from_le_bytes(word);
            } else {
                out.extend([0; 4]);
            }
        }
        out.extend([0; 4]);
        if ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) - 1.).abs() >= 0.001 {
            return Err("CD01 direction is not a unit vector".into());
        }
    }
    Ok(out)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256, with the processor's own instructions where it has them.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(data).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&sha256(&million)),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    /// Synthetic PE: the section rules (first match, file word vs. mapped
    /// extent with zero fill) on a made-up image, not game data.
    #[test]
    fn section_rules_follow_the_python_readers() {
        let mut raw = vec![0u8; 0x400];
        raw[..2].copy_from_slice(b"MZ");
        raw[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        raw[0x80..0x84].copy_from_slice(b"PE\0\0");
        raw[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        raw[0x94..0x96].copy_from_slice(&0xe0u16.to_le_bytes());
        raw[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        raw[0x98 + 28..0x98 + 32].copy_from_slice(&0x400000u32.to_le_bytes());
        let s = 0x98 + 0xe0;
        for (i, v) in [0x100u32, 0x1000, 0x10, 0x200].iter().enumerate() {
            raw[s + 8 + i * 4..s + 12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        raw[0x20c..0x210].copy_from_slice(&[1, 2, 3, 4]);
        let pe = Pe::parse(&raw).unwrap();
        assert_eq!(pe.file_word(0x40100c).unwrap(), [1, 2, 3, 4]);
        assert!(pe.file_word(0x40100e).is_err());
        assert_eq!(pe.mapped(0x40100e, 4).unwrap(), [3, 4, 0, 0]);
        assert_eq!(pe.mapped(0x401080, 4).unwrap(), [0; 4]);
        assert!(pe.mapped(0x4010fe, 4).is_err());
        assert!(GameImage::open(&raw).is_err());
    }

    #[test]
    fn feral_parameters_match_the_verified_pc_tables() {
        let Some(app) = std::env::var_os("GRID_MAC_APP") else {
            eprintln!("skipped: set GRID_MAC_APP to a purchased Feral GRID.app 1.0");
            return;
        };
        let app = std::path::PathBuf::from(app);
        crate::install::validate_desktop_copy(&app).unwrap();
        let data = crate::install::data_root(&app);
        let exe = std::fs::read(crate::install::parameter_image(&data)).unwrap();
        assert_eq!(hex(&sha256(&exe)), feral::SHA256);
        for (result, expected) in [
            (body_impact(&exe), "493380e174053568b81e90917fe8f55c0b2f43ee6c9a7715614f20b8c271946d"),
            (deformation(&exe), "5d48e35d630315b50a7e07450501e6e90d43311a8552bc98367c3e69f9c93292"),
            (contact_directions(&exe), "ea8d8bff5270d5b75410f822c3e784a66399b7aae4e39365f8f54747639179c7"),
        ] {
            assert_eq!(hex(&sha256(&result.unwrap())), expected);
        }
    }

    /// The Rust readers give the bytes the Python tools wrote (local/*.bin).
    #[test]
    #[ignore = "needs the purchased grid.exe and the private Python outputs"]
    fn derived_parameters_equal_the_python_output() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let exe = grid_formats::game_fs::read(root.join("grid.exe")).unwrap();
        let bp01 = body_impact(&exe).unwrap();
        let df01 = deformation(&exe).unwrap();
        let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
        assert_eq!(bp01, read("GRID_BODY_EVENT_PARAMETERS"));
        assert_eq!(df01, read("GRID_DEFORMATION_PARAMETERS"));
        crate::body_impact_parameters::read(&bp01).unwrap();
        crate::deformation_parameters::read(&df01).unwrap();

        if let Some(gog) = std::env::var_os("GRID_GOG_GAME_ROOT") {
            let gog = crate::install::resolve_case(std::path::Path::new(&gog), "grid.exe");
            let gog_exe = grid_formats::game_fs::read(gog).unwrap();
            assert_eq!(body_impact(&gog_exe).unwrap(), bp01);
            assert_eq!(deformation(&gog_exe).unwrap(), df01);
            assert_eq!(contact_directions(&gog_exe).unwrap(), contact_directions(&exe).unwrap());
        }
    }

    /// CD01 from the Steam file alone equals the file made from the unpacked
    /// image (tools/extract_contact_directions.py). Skips without the inputs.
    #[test]
    fn contact_directions_equal_the_prepared_file() {
        let Some(root) = std::env::var_os("GRID_GAME_ROOT") else {
            eprintln!("skipped: GRID_GAME_ROOT is not set");
            return;
        };
        let prepared = std::env::var_os("GRID_CONTACT_DIRECTIONS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../local/body-contact-directions.bin")
            });
        let (Ok(exe), Ok(prepared)) = (
            grid_formats::game_fs::read(std::path::Path::new(&root).join("grid.exe")),
            grid_formats::game_fs::read(&prepared),
        ) else {
            eprintln!("skipped: grid.exe or the prepared CD01 is absent");
            return;
        };
        let cd01 = contact_directions(&exe).unwrap();
        assert_eq!(cd01.len(), 712);
        assert_eq!(cd01, prepared);
    }

    /// Every recipe lane is an aligned `.rdata` word, never code.
    #[test]
    fn contact_direction_sources_are_rdata_words() {
        for address in CD01_SOURCES.iter().flatten().filter(|&&a| a != 0) {
            assert!((0xc89000..0xda59a4).contains(address) && address % 4 == 0);
        }
        assert_eq!(CD01_SOURCES.iter().flatten().filter(|&&a| a != 0).count(), 119);
    }
}
