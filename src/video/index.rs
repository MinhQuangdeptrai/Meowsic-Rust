//! Build a conventional sample table for single-track DASH/AVC files.
//! Leave mdat payloads in place and append a new moov. No transcoding.
use std::io::{self, Read, Seek, SeekFrom, Write};
type Result<T> = io::Result<T>;
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "MP4 không được hỗ trợ")
}
fn word(input: &mut &[u8]) -> Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}
fn next<'a>(input: &mut &'a [u8]) -> Result<([u8; 4], &'a [u8])> {
    let len = word(input)?.checked_sub(8).ok_or_else(invalid)? as usize;
    let mut name = [0; 4];
    input.read_exact(&mut name)?;
    let (body, tail) = input.split_at_checked(len).ok_or_else(invalid)?;
    *input = tail;
    Ok((name, body))
}
fn atom(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = ((8 + data.len()) as u32).to_be_bytes().to_vec();
    v.extend(name);
    v.extend(data);
    v
}
fn table(name: &[u8; 4], values: &[u32], cols: usize) -> Vec<u8> {
    let mut body = vec![0; 4];
    if name == b"stsz" {
        body.extend([0; 4]);
    }
    body.extend(((values.len() / cols) as u32).to_be_bytes());
    for v in values {
        body.extend(v.to_be_bytes());
    }
    atom(name, &body)
}
#[derive(Default)]
struct Index {
    sizes: Vec<u32>,
    times: Vec<u32>,
    offsets: Vec<u32>,
    sync: Vec<u32>,
    chunks: Vec<u32>,
    mapping: Vec<u32>,
}
fn run(v: &mut Vec<u32>, value: u32) {
    if v.last() == Some(&value) {
        let i = v.len() - 2;
        v[i] += 1;
    } else {
        v.extend([1, value]);
    }
}
impl Index {
    fn fragment(&mut self, mut input: &[u8], base: u32, limit: u32) -> Result<()> {
        let mut duration = 0;
        let mut size = 0;
        let mut flags = 0;
        while !input.is_empty() {
            let (name, mut data) = next(&mut input)?;
            match &name {
                b"traf" => self.fragment_leaf(data, base, limit)?,
                b"tfhd" => {
                    let f = word(&mut data)?;
                    word(&mut data)?;
                    if f & 1 != 0 {
                        return Err(invalid());
                    }
                    if f & 2 != 0 {
                        word(&mut data)?;
                    }
                    if f & 8 != 0 {
                        duration = word(&mut data)?;
                    }
                    if f & 16 != 0 {
                        size = word(&mut data)?;
                    }
                    if f & 32 != 0 {
                        flags = word(&mut data)?;
                    }
                }
                b"trun" => {
                    let f = word(&mut data)?;
                    let n = word(&mut data)?;
                    if n == 0 || n as usize + self.sizes.len() > 500000 || f & 1 == 0 {
                        return Err(invalid());
                    }
                    let mut offset = base.checked_add(word(&mut data)?).ok_or_else(invalid)?;
                    let first = if f & 4 != 0 { word(&mut data)? } else { flags };
                    self.chunks.push(offset);
                    self.mapping.extend([self.chunks.len() as u32, n, 1]);
                    for i in 0..n {
                        let d = if f & 256 != 0 {
                            word(&mut data)?
                        } else {
                            duration
                        };
                        let s = if f & 512 != 0 { word(&mut data)? } else { size };
                        let k = if f & 1024 != 0 {
                            word(&mut data)?
                        } else if i == 0 {
                            first
                        } else {
                            flags
                        };
                        let c = if f & 2048 != 0 { word(&mut data)? } else { 0 };
                        offset = offset.checked_add(s).ok_or_else(invalid)?;
                        if d == 0 || s == 0 || offset > limit {
                            return Err(invalid());
                        }
                        self.sizes.push(s);
                        if k & 65536 == 0 {
                            self.sync.push(self.sizes.len() as u32);
                        }
                        run(&mut self.times, d);
                        run(&mut self.offsets, c);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn fragment_leaf(&mut self, mut body: &[u8], base: u32, limit: u32) -> Result<()> {
        let mut scan = body;
        while !scan.is_empty() {
            if &next(&mut scan)?.0 == b"traf" {
                return Err(invalid());
            }
        }
        self.fragment(std::mem::take(&mut body), base, limit)
    }
    fn rebuild(&self, mut input: &[u8], depth: usize) -> Result<Vec<u8>> {
        if depth > 6 {
            return Err(invalid());
        }
        let mut result = Vec::new();
        while !input.is_empty() {
            let (name, body) = next(&mut input)?;
            match &name {
                b"mvex" => {}
                b"trak" | b"mdia" | b"minf" => {
                    result.extend(atom(&name, &self.rebuild(body, depth + 1)?))
                }
                b"stbl" => {
                    let mut st = body;
                    let (id, desc) = next(&mut st)?;
                    if &id != b"stsd" {
                        return Err(invalid());
                    }
                    let mut data = atom(&id, desc);
                    for part in [
                        table(b"stts", &self.times, 2),
                        table(b"ctts", &self.offsets, 2),
                        table(b"stss", &self.sync, 1),
                        table(b"stsc", &self.mapping, 3),
                        table(b"stsz", &self.sizes, 1),
                        table(b"stco", &self.chunks, 1),
                    ] {
                        data.extend(part);
                    }
                    result.extend(atom(b"stbl", &data));
                }
                _ => result.extend(atom(&name, body)),
            }
        }
        Ok(result)
    }
}
pub fn prepare(path: &std::path::Path) -> Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let len = f.metadata()?.len();
    let mut at = 0;
    let mut moov = Vec::new();
    let mut discard = Vec::new();
    let mut index = Index::default();
    while at < len {
        f.seek(SeekFrom::Start(at))?;
        let mut buf = [0; 8];
        f.read_exact(&mut buf)?;
        let size = word(&mut &buf[..])? as u64;
        if size < 8 || at + size > len {
            return Err(invalid());
        }
        match &buf[4..] {
            b"moov" | b"moof" => {
                if size > 8 * 1024 * 1024 {
                    return Err(invalid());
                }
                let mut data = vec![0; size as usize - 8];
                f.read_exact(&mut data)?;
                if &buf[4..] == b"moov" {
                    moov = data;
                } else {
                    index.fragment(&data, at as u32, len as u32)?;
                }
                discard.push(at + 4);
            }
            b"sidx" => discard.push(at + 4),
            _ => {}
        }
        at += size;
    }
    if index.sizes.is_empty() {
        return Ok(());
    }
    let updated = index.rebuild(&moov, 0)?;
    for pos in discard {
        f.seek(SeekFrom::Start(pos))?;
        f.write_all(b"free")?;
    }
    f.seek(SeekFrom::Start(8))?;
    f.write_all(b"isom")?;
    f.seek(SeekFrom::End(0))?;
    f.write_all(&atom(b"moov", &updated))?;
    Ok(())
}
#[test]
fn reject_invalid_samples() {
    assert!(next(&mut &b"\x00\x00\x00\x07moof"[..]).is_err());
    let mut idx = Index::default();
    let mut data = vec![];
    for word in [0x701u32, 1, 96, 1000, 120, 0] {
        data.extend(word.to_be_bytes());
    }
    assert!(idx.fragment(&atom(b"trun", &data), 0, 150).is_err());
    let mut ok = Index::default();
    ok.fragment(&atom(b"trun", &data), 0, 216).unwrap();
    assert_eq!(ok.sizes, [120]);
    assert_eq!(ok.sync, [1]);
}
