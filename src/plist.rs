//! Reads binary property lists (`bplist00`), the format macOS keeps its
//! preferences in.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Real(f64),
    String(String),
    Data(Vec<u8>),
    Array(Vec<Value>),
    Dict(Vec<(String, Value)>),
    Uid(u64),
    Null,
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    pub fn real(&self) -> Option<f64> {
        match self {
            Value::Real(n) => Some(*n),
            Value::Int(n) => Some(*n as f64),
            _ => None,
        }
    }

    pub fn array(&self) -> &[Value] {
        match self {
            Value::Array(items) => items,
            _ => &[],
        }
    }
}

pub fn read(path: &std::path::Path) -> Option<Value> {
    parse(&std::fs::read(path).ok()?)
}

pub fn parse(bytes: &[u8]) -> Option<Value> {
    if !bytes.starts_with(b"bplist00") || bytes.len() < 40 {
        return None;
    }
    let trailer = &bytes[bytes.len() - 32..];
    let offset_size = trailer[6] as usize;
    let ref_size = trailer[7] as usize;
    let be = |b: &[u8]| b.iter().fold(0u64, |n, &x| n << 8 | x as u64);
    let count = be(&trailer[8..16]) as usize;
    let top = be(&trailer[16..24]) as usize;
    let table = be(&trailer[24..32]) as usize;
    let offsets = (0..count)
        .map(|i| {
            Some(be(bytes.get(table + i * offset_size..table + (i + 1) * offset_size)?) as usize)
        })
        .collect::<Option<Vec<_>>>()?;
    Reader {
        bytes,
        offsets,
        ref_size,
    }
    .object(top, 0)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offsets: Vec<usize>,
    ref_size: usize,
}

impl Reader<'_> {
    fn be(&self, at: usize, len: usize) -> Option<u64> {
        Some(
            self.bytes
                .get(at..at + len)?
                .iter()
                .fold(0u64, |n, &x| n << 8 | x as u64),
        )
    }

    /// The length in a marker's low nibble, or in the integer after it.
    fn length(&self, at: usize, nibble: u8) -> Option<(usize, usize)> {
        if nibble != 0xf {
            return Some((nibble as usize, at + 1));
        }
        let marker = *self.bytes.get(at + 1)?;
        let size = 1usize << (marker & 0xf);
        Some((self.be(at + 2, size)? as usize, at + 2 + size))
    }

    fn refs(&self, at: usize, n: usize) -> Option<Vec<usize>> {
        (0..n)
            .map(|i| {
                self.be(at + i * self.ref_size, self.ref_size)
                    .map(|r| r as usize)
            })
            .collect()
    }

    fn object(&self, index: usize, depth: usize) -> Option<Value> {
        if depth > 32 {
            return None;
        }
        let at = *self.offsets.get(index)?;
        let marker = *self.bytes.get(at)?;
        let nibble = marker & 0xf;
        Some(match marker >> 4 {
            0x0 => match marker {
                0x08 => Value::Bool(false),
                0x09 => Value::Bool(true),
                _ => Value::Null,
            },
            0x1 => {
                let size = 1usize << nibble;
                let raw = self.be(at + 1, size.min(8))?;
                Value::Int(match size {
                    1 => raw as i64,
                    2 => raw as i16 as i64,
                    4 => raw as u32 as i64,
                    _ => raw as i64,
                })
            }
            0x2 => match nibble {
                2 => Value::Real(f32::from_bits(self.be(at + 1, 4)? as u32) as f64),
                3 => Value::Real(f64::from_bits(self.be(at + 1, 8)?)),
                _ => return None,
            },
            0x3 => Value::Real(f64::from_bits(self.be(at + 1, 8)?)),
            0x4 => {
                let (len, start) = self.length(at, nibble)?;
                Value::Data(self.bytes.get(start..start + len)?.to_vec())
            }
            0x5 => {
                let (len, start) = self.length(at, nibble)?;
                Value::String(
                    String::from_utf8_lossy(self.bytes.get(start..start + len)?).into_owned(),
                )
            }
            0x6 => {
                let (len, start) = self.length(at, nibble)?;
                let units: Vec<u16> = self
                    .bytes
                    .get(start..start + len * 2)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                Value::String(String::from_utf16_lossy(&units))
            }
            0x8 => Value::Uid(self.be(at + 1, nibble as usize + 1)?),
            0xa | 0xc => {
                let (len, start) = self.length(at, nibble)?;
                let items = self.refs(start, len)?;
                Value::Array(
                    items
                        .into_iter()
                        .map(|i| self.object(i, depth + 1))
                        .collect::<Option<_>>()?,
                )
            }
            0xd => {
                let (len, start) = self.length(at, nibble)?;
                let keys = self.refs(start, len)?;
                let values = self.refs(start + len * self.ref_size, len)?;
                let mut entries = Vec::with_capacity(len);
                for (k, v) in keys.into_iter().zip(values) {
                    let Value::String(key) = self.object(k, depth + 1)? else {
                        return None;
                    };
                    entries.push((key, self.object(v, depth + 1)?));
                }
                Value::Dict(entries)
            }
            _ => return None,
        })
    }
}

/// The objects of an `NSKeyedArchiver` archive, with `UID` links to follow.
pub fn archived(data: &[u8]) -> Option<Vec<Value>> {
    match parse(data)?.get("$objects")? {
        Value::Array(objects) => Some(objects.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `{"name": "Dark", "n": 4, "on": true, "list": [1.5, "é"]}`, written by hand.
    fn sample() -> Vec<u8> {
        let mut b = b"bplist00".to_vec();
        let mut offsets = Vec::new();
        let mut obj = |b: &mut Vec<u8>, bytes: &[u8]| {
            offsets.push(b.len() as u8);
            b.extend_from_slice(bytes);
        };
        // 0: the dict, 4 keys (1-4) and 4 values (5-8).
        obj(&mut b, &[0xd4, 1, 2, 3, 4, 5, 6, 7, 8]);
        obj(&mut b, &[0x54, b'n', b'a', b'm', b'e']);
        obj(&mut b, &[0x51, b'n']);
        obj(&mut b, &[0x52, b'o', b'n']);
        obj(&mut b, &[0x54, b'l', b'i', b's', b't']);
        obj(&mut b, &[0x54, b'D', b'a', b'r', b'k']);
        obj(&mut b, &[0x10, 4]);
        obj(&mut b, &[0x09]);
        obj(&mut b, &[0xa2, 9, 10]);
        let mut real = vec![0x23];
        real.extend(1.5f64.to_bits().to_be_bytes());
        obj(&mut b, &real);
        obj(&mut b, &[0x61, 0x00, 0xe9]);
        let table = b.len() as u64;
        b.extend(offsets.iter());
        b.extend([0, 0, 0, 0, 0, 0, 1, 1]);
        b.extend((offsets.len() as u64).to_be_bytes());
        b.extend(0u64.to_be_bytes());
        b.extend(table.to_be_bytes());
        b
    }

    #[test]
    fn reads_a_dictionary() {
        let v = parse(&sample()).unwrap();
        assert_eq!(v.get("name").and_then(Value::str), Some("Dark"));
        assert_eq!(v.get("n").and_then(Value::int), Some(4));
        assert_eq!(v.get("on"), Some(&Value::Bool(true)));
        let list = v.get("list").unwrap().array();
        assert_eq!(list[0].real(), Some(1.5));
        assert_eq!(list[1].str(), Some("é"));
    }

    #[test]
    fn rejects_other_formats() {
        assert!(parse(b"<?xml version=\"1.0\"?>").is_none());
        let mut broken = sample();
        broken.truncate(30);
        assert!(parse(&broken).is_none());
    }
}
