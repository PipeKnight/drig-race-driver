//! Bink 1 films (`video/*.bik`): the container, its pictures ([`Video`]) and its sound ([`Audio`]).
//!
//! The container is read as FFmpeg `libavformat/bink.c` does (af0e760d, 28 December 2026), Copyright (c)
//! 2008-2010 Peter Ross, (c) 2009 Daniel Verkamp, LGPL-2.1-or-later.
//! Notice: LICENSES/FFmpeg-Bink-LGPL-2.1-NOTICE.txt.
mod audio;
mod bits;
mod tables;
mod video;

pub use audio::Audio;
pub use video::{Plane, Video};

use std::{
    fmt,
    io::{Read, Seek, SeekFrom},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self("the film cannot be read")
    }
}
pub type Result<T> = std::result::Result<T, Error>;

/// One sound track; a film with a voice has one per language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub rate: u32,
    pub channels: u16,
    pub cosine: bool,
    pub id: u32,
}

/// An open film.
pub struct Film<R> {
    file: R,
    pub width: usize,
    pub height: usize,
    /// Pictures per second, as a fraction.
    pub rate: (u32, u32),
    pub tracks: Vec<Track>,
    version: u8,
    flags: u32,
    /// Where each picture's packet starts, and the end of the last one.
    index: Vec<u64>,
}

/// The data of one picture and the sound that belongs to it.
#[derive(Default)]
pub struct Packet {
    data: Vec<u8>,
    /// Per track, then the picture.
    parts: Vec<std::ops::Range<usize>>,
}

impl Packet {
    /// The sound of a track, for [`Audio::decode`]; often empty.
    pub fn sound(&self, track: usize) -> Option<&[u8]> {
        let part = self.parts.get(track).filter(|p| track + 1 < self.parts.len() && p.len() > 4)?;
        Some(&self.data[part.clone()])
    }

    pub fn picture(&self) -> &[u8] {
        self.parts.last().map_or(&[], |part| &self.data[part.clone()])
    }
}

fn word(file: &mut impl Read) -> Result<u32> {
    let mut b = [0; 4];
    file.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

impl<R: Read + Seek> Film<R> {
    pub fn open(mut file: R) -> Result<Self> {
        let mut head = [0; 44];
        file.read_exact(&mut head)?;
        let at = |i: usize| u32::from_le_bytes(head[4 * i..][..4].try_into().unwrap());
        let version = head[3];
        if &head[..3] != b"BIK" || !matches!(version, b'f'..=b'i' | b'k') {
            return Err(Error("not a Bink 1 film"));
        }
        let (end, frames, width, height) = (u64::from(at(1)) + 8, at(2), at(5) as usize, at(6) as usize);
        let (rate, flags, tracks) = ((at(7), at(8)), at(9), at(10) as usize);
        if !(1..=1_000_000).contains(&frames) || !(1..=7680).contains(&width) || !(1..=4800).contains(&height) {
            return Err(Error("a film of an impossible size"));
        }
        if rate.0 == 0 || rate.1 == 0 || tracks > 256 {
            return Err(Error("a damaged film header"));
        }
        if version == b'k' {
            word(&mut file)?;
        }
        // The most sound a packet unpacks to.
        for _ in 0..tracks {
            word(&mut file)?;
        }
        let mut list = Vec::new();
        for _ in 0..tracks {
            let track = word(&mut file)?;
            let channels = if track >> 16 & 0x2000 != 0 { 2 } else { 1 };
            list.push(Track { rate: track & 0xffff, channels, cosine: track >> 16 & 0x1000 != 0, id: 0 });
        }
        for track in &mut list {
            track.id = word(&mut file)?;
        }
        // The lowest bit marks a picture that needs none before it.
        let mut index = Vec::with_capacity(frames as usize + 1);
        for _ in 0..frames {
            index.push(u64::from(word(&mut file)? & !1));
        }
        index.push(end);
        if index.windows(2).any(|w| w[1] <= w[0]) {
            return Err(Error("a damaged list of pictures"));
        }
        Ok(Self { file, width, height, rate, tracks: list, version, flags, index })
    }

    /// Number of pictures.
    pub fn frames(&self) -> usize {
        self.index.len() - 1
    }

    pub fn video(&self) -> Video {
        Video::new(self.width, self.height, self.version, self.flags)
    }

    /// Reads the data of picture `n` into `packet`.
    pub fn read(&mut self, n: usize, packet: &mut Packet) -> Result<()> {
        let (from, to) = (self.index[n], self.index[n + 1]);
        if self.file.stream_position()? != from {
            self.file.seek(SeekFrom::Start(from))?;
        }
        packet.parts.clear();
        packet.data.clear();
        (&mut self.file).take(to - from).read_to_end(&mut packet.data)?;
        if packet.data.len() as u64 != to - from {
            return Err(Error("the film is cut short"));
        }
        let mut at = 0;
        for _ in &self.tracks {
            let len = packet.data.get(at..at + 4).ok_or(Error("a damaged sound length"))?;
            let len = u32::from_le_bytes(len.try_into().unwrap()) as usize;
            at += 4;
            if len > packet.data.len() - at {
                return Err(Error("a damaged sound length"));
            }
            packet.parts.push(at..at + len);
            at += len;
        }
        packet.parts.push(at..packet.data.len());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn small() -> Vec<u8> {
        let mut b = b"BIKi".to_vec();
        for v in [0, 2, 12, 0, 16, 16, 30000, 1001, 0, 1, 0x100, 48000 | 0x3000 << 16, 7, 65, 76] {
            b.extend(u32::to_le_bytes(v));
        }
        // Two pictures: five bytes of sound and a byte of picture; no sound and four bytes.
        b.extend([5, 0, 0, 0, 1, 2, 3, 4, 5, 6, 0, 0]);
        b.extend([0, 0, 0, 0, 9, 9, 9, 9]);
        let end = b.len() as u32 - 8;
        b[4..8].copy_from_slice(&end.to_le_bytes());
        b
    }

    #[test]
    fn packets_split_into_sound_and_picture() {
        let mut film = Film::open(Cursor::new(small())).unwrap();
        assert_eq!((film.width, film.height, film.frames(), film.rate), (16, 16, 2, (30000, 1001)));
        assert_eq!(film.tracks, [Track { rate: 48000, channels: 2, cosine: true, id: 7 }]);
        let mut packet = Packet::default();
        film.read(1, &mut packet).unwrap();
        assert_eq!((packet.sound(0), packet.picture()), (None, &[9; 4][..]));
        film.read(0, &mut packet).unwrap();
        assert_eq!((packet.sound(0), packet.sound(1)), (Some(&[1, 2, 3, 4, 5][..]), None));
        assert_eq!(packet.picture(), [6, 0, 0]);
    }

    #[test]
    fn damaged_films_are_refused() {
        let good = small();
        for cut in 0..64 {
            assert!(Film::open(Cursor::new(&good[..cut])).is_err(), "{cut}");
        }
        for (at, value) in [(3, b'b'), (8, 0), (20, 0), (28, 0), (60, 0)] {
            let mut bad = good.clone();
            bad[at..at + if at == 3 { 1 } else { 4 }].fill(0);
            bad[at] = value;
            assert!(Film::open(Cursor::new(bad)).is_err(), "{at}");
        }
        let mut film = Film::open(Cursor::new(&good[..good.len() - 1])).unwrap();
        assert!(film.read(1, &mut Packet::default()).is_err());
    }
}
