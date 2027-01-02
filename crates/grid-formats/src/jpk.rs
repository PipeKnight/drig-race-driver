use crate::{Cursor, Result, fail, range};
use std::ops::Range;

#[derive(Debug)]
pub struct Entry<'a> {
    pub name: &'a [u8],
    pub uncompressed_size: u32,
    pub stored_data: Range<usize>,
    pub unknown: [u32; 4],
}
#[derive(Debug)]
pub struct Jpk<'a> {
    pub alignment: u32,
    pub unknown_header: [u32; 5],
    pub entries: Vec<Entry<'a>>,
}

/// Inspect the observed GRID JPAK table; does not decompress or extract entries.
pub fn inspect(bytes: &[u8]) -> Result<Jpk<'_>> {
    let mut c = Cursor { bytes, pos: 0 };
    if c.take(4)? != b"JPAK" {
        return fail(0, "expected JPAK magic");
    }
    let version = c.le()?;
    if version != 0 {
        return fail(4, "unsupported JPAK header variant");
    }
    let count = c.le()? as usize;
    let alignment = c.le()?;
    let unknown_header = [version, c.le()?, c.le()?, c.le()?, c.le()?];
    if count > 100_000 || count > (bytes.len() - c.pos) / 32 {
        return fail(8, "entry table cannot fit file or exceeds inspector limit");
    }
    let table_end = c.pos + count * 32;
    let mut entries = Vec::new();
    for _ in 0..count {
        let name_offset = c.le()? as usize;
        let uncompressed_size = c.le()?;
        let data_offset = c.le()? as usize;
        let stored_size = c.le()? as usize;
        let unknown = [c.le()?, c.le()?, c.le()?, c.le()?];
        if name_offset < table_end {
            return fail(name_offset, "entry name overlaps header or table");
        }
        let name_tail = bytes.get(name_offset..).ok_or(crate::Error {
            offset: name_offset,
            message: "entry name offset exceeds file",
        })?;
        // Bound the search too: avoid scanning the full file for every entry.
        let length = name_tail
            .iter()
            .take(4097)
            .position(|&b| b == 0)
            .ok_or(crate::Error {
                offset: name_offset,
                message: "entry name exceeds 4096 bytes or is not NUL terminated",
            })?;
        if data_offset < table_end && stored_size != 0 {
            return fail(data_offset, "entry payload overlaps header or table");
        }
        entries.push(Entry {
            name: &name_tail[..length],
            uncompressed_size,
            stored_data: range(data_offset, stored_size, bytes.len())?,
            unknown,
        });
    }
    Ok(Jpk {
        alignment,
        unknown_header,
        entries,
    })
}

/// One uncompressed file for [`write`].
#[derive(Debug, Clone, Copy)]
pub struct File<'a> {
    pub name: &'a [u8],
    pub data: &'a [u8],
    /// The entry's words 4 and 5. In the original archives they read as a
    /// Windows FILETIME, high word first; no consumer was traced.
    pub time: [u32; 2],
}

/// Write an uncompressed JPAK archive laid out as GRID's track archives:
/// table, an empty name, the names in table order, then the payloads, each
/// zero-padded to `alignment`. All 102 installed `track.jpk` have ascending
/// names, so other orders are refused. An error's offset is the file's index.
pub fn write(alignment: u32, time: [u32; 2], files: &[File<'_>]) -> Result<Vec<u8>> {
    if !alignment.is_power_of_two() {
        return fail(0, "JPAK alignment must be a power of two");
    }
    if files.len() > 100_000 {
        return fail(files.len(), "JPAK entry count exceeds inspector limit");
    }
    for (i, f) in files.iter().enumerate() {
        if f.name.is_empty() || f.name.len() > 4096 || f.name.contains(&0) {
            return fail(i, "invalid JPAK entry name");
        }
        if i > 0 && files[i - 1].name >= f.name {
            return fail(i, "JPAK entry names must be unique and ascending");
        }
    }
    let word = |i: usize, n: usize| match u32::try_from(n) {
        Ok(n) => Ok(n),
        Err(_) => fail(i, "JPAK archive exceeds 4 GiB"),
    };
    let align = |n: usize| n.next_multiple_of(alignment as usize);
    let names = 32 + files.len() * 32;
    let mut name_offset = names + 1;
    let mut data_offset =
        align(name_offset + files.iter().map(|f| f.name.len() + 1).sum::<usize>());

    let mut out = b"JPAK".to_vec();
    for w in [
        0,
        files.len() as u32,
        alignment,
        0,
        names as u32,
        time[0],
        time[1],
    ] {
        out.extend(w.to_le_bytes());
    }
    for (i, f) in files.iter().enumerate() {
        let size = word(i, f.data.len())?;
        for w in [
            word(i, name_offset)?,
            size,
            word(i, data_offset)?,
            size,
            f.time[0],
            f.time[1],
            0,
            0,
        ] {
            out.extend(w.to_le_bytes());
        }
        name_offset += f.name.len() + 1;
        data_offset = align(data_offset + f.data.len());
    }
    out.push(0);
    for f in files {
        out.extend(f.name);
        out.push(0);
    }
    out.resize(align(out.len()), 0);
    for f in files {
        out.extend(f.data);
        out.resize(align(out.len()), 0);
    }
    Ok(out)
}
