//! A reader for GVDB, the hash-table file format dconf databases and GLib's
//! compiled schemas are stored in. Only lookups are supported.

pub struct Table<'a> {
    data: &'a [u8],
    buckets: &'a [u8],
    items: &'a [u8],
}

pub struct Item<'a> {
    pub kind: u8,
    pub value: &'a [u8],
    start: u32,
    end: u32,
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn hash(key: &str) -> u32 {
    key.bytes().fold(5381u32, |h, b| {
        h.wrapping_mul(33).wrapping_add(b as i8 as i32 as u32)
    })
}

impl<'a> Table<'a> {
    pub fn open(data: &'a [u8]) -> Option<Table<'a>> {
        if data.get(..8)? != b"GVariant" {
            return None;
        }
        Table::at(data, u32_at(data, 16)?, u32_at(data, 20)?)
    }

    fn at(data: &'a [u8], start: u32, end: u32) -> Option<Table<'a>> {
        let table = data.get(start as usize..end as usize)?;
        let blooms = (u32_at(table, 0)? & ((1 << 27) - 1)) as usize;
        let n_buckets = u32_at(table, 4)? as usize;
        let buckets_at = 8 + blooms * 4;
        let items_at = buckets_at + n_buckets * 4;
        Some(Table {
            data,
            buckets: table.get(buckets_at..items_at)?,
            items: table.get(items_at..)?,
        })
    }

    pub fn get(&self, key: &str) -> Option<Item<'a>> {
        let n_buckets = self.buckets.len() / 4;
        if n_buckets == 0 {
            return None;
        }
        let h = hash(key);
        let bucket = h as usize % n_buckets;
        let first = u32_at(self.buckets, bucket * 4)? as usize;
        let last = if bucket + 1 == n_buckets {
            self.items.len() / 24
        } else {
            u32_at(self.buckets, (bucket + 1) * 4)? as usize
        };
        (first..last).find_map(|i| {
            let item = self.items.get(i * 24..i * 24 + 24)?;
            if u32_at(item, 0)? != h || !self.key_is(i, key)? {
                return None;
            }
            let (start, end) = (u32_at(item, 16)?, u32_at(item, 20)?);
            Some(Item {
                kind: item[14],
                value: self.data.get(start as usize..end as usize)?,
                start,
                end,
            })
        })
    }

    /// Keys are stored as a suffix of their parent item's key.
    fn key_is(&self, index: usize, key: &str) -> Option<bool> {
        let item = self.items.get(index * 24..index * 24 + 24)?;
        let parent = u32_at(item, 4)?;
        let start = u32_at(item, 8)? as usize;
        let size = u16::from_le_bytes(item.get(12..14)?.try_into().ok()?) as usize;
        let part = self.data.get(start..start + size)?;
        let Some(rest) = key.as_bytes().strip_suffix(part) else {
            return Some(false);
        };
        if parent == u32::MAX {
            return Some(rest.is_empty());
        }
        self.key_is(parent as usize, std::str::from_utf8(rest).ok()?)
    }

    pub fn table(&self, key: &str) -> Option<Table<'a>> {
        let item = self.get(key).filter(|i| i.kind == b'H')?;
        Table::at(self.data, item.start, item.end)
    }
}

/// A serialised variant: the value, a NUL, then its type string.
pub fn variant(bytes: &[u8]) -> Option<(&[u8], &str)> {
    let sep = bytes.iter().rposition(|&b| b == 0)?;
    Some((&bytes[..sep], std::str::from_utf8(&bytes[sep + 1..]).ok()?))
}

pub fn string(value: &[u8]) -> Option<String> {
    let s = value.strip_suffix(b"\0")?;
    String::from_utf8(s.to_vec()).ok()
}

pub fn int32(value: &[u8]) -> Option<i32> {
    Some(i32::from_le_bytes(value.get(..4)?.try_into().ok()?))
}

/// A compiled schema key is a tuple whose first member is the default. When
/// more members follow, the end of the first is the last framing offset.
pub fn schema_default(tuple: &[u8], kind: &str) -> Option<Vec<u8>> {
    match kind {
        "i" | "u" => tuple.get(..4).map(<[u8]>::to_vec),
        "b" => tuple.get(..1).map(<[u8]>::to_vec),
        _ => {
            let size = match tuple.len() {
                0..=0xff => 1,
                0x100..=0xffff => 2,
                _ => 4,
            };
            let mut end = [0u8; 4];
            end[..size].copy_from_slice(tuple.get(tuple.len().checked_sub(size)?..)?);
            let end = u32::from_le_bytes(end) as usize;
            let first = match tuple.get(..end) {
                Some(s) if end > 0 && end + size <= tuple.len() && s.ends_with(b"\0") => s,
                _ => tuple,
            };
            Some(first.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_like_glib() {
        assert_eq!(hash(""), 5381);
        assert_eq!(hash("a"), 5381 * 33 + 97);
    }

    #[test]
    fn variant_split() {
        let (value, kind) = variant(b"Adwaita\0\0s").unwrap();
        assert_eq!(kind, "s");
        assert_eq!(string(value).as_deref(), Some("Adwaita"));
    }
}
