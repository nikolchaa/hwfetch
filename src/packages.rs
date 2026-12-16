#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::fs::File;
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(any(target_os = "linux", windows))]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::time::UNIX_EPOCH;

/// Installed package counts per manager, largest first.
pub fn counts() -> Vec<(&'static str, u64)> {
    #[cfg(target_os = "linux")]
    let mut cache = Cache::load();
    let mut out = Vec::new();
    let mut push = |name, n: Option<u64>| {
        if let Some(n) = n.filter(|&n| n > 0) {
            out.push((name, n));
        }
    };

    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        push(
            "rpm",
            [
                "/var/lib/rpm/rpmdb.sqlite",
                "/usr/lib/sysimage/rpm/rpmdb.sqlite",
            ]
            .iter()
            .find(|p| Path::new(p).exists())
            .and_then(|p| cache.get("rpm", Path::new(p), || sqlite_rows(Path::new(p), "Name"))),
        );
        push(
            "dpkg",
            cache.get("dpkg", Path::new("/var/lib/dpkg/status"), dpkg),
        );
        push(
            "pacman",
            dirs("/var/lib/pacman/local").map(|n| n.saturating_sub(1)),
        );
        push(
            "apk",
            cache.get("apk", Path::new("/lib/apk/db/installed"), || {
                lines_starting("/lib/apk/db/installed", "P:")
            }),
        );
        push("xbps", xbps());
        push("emerge", gentoo());
        push(
            "flatpak",
            Some(
                flatpak(Path::new("/var/lib/flatpak"))
                    + flatpak(&home.join(".local/share/flatpak")),
            ),
        );
        push("snap", dirs("/snap").map(|n| n.saturating_sub(2)));
    }
    #[cfg(target_os = "macos")]
    {
        let brew = ["/opt/homebrew", "/usr/local"]
            .iter()
            .filter_map(|p| {
                Some(dirs(&format!("{p}/Cellar"))? + dirs(&format!("{p}/Caskroom")).unwrap_or(0))
            })
            .max();
        push("brew", brew);
        push("macports", dirs("/opt/local/var/macports/software"));
    }
    #[cfg(windows)]
    {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default();
        push(
            "scoop",
            dirs(&home.join("scoop/apps").to_string_lossy()).map(|n| n.saturating_sub(1)),
        );
        push("choco", dirs("C:/ProgramData/chocolatey/lib"));
    }

    #[cfg(target_os = "linux")]
    cache.save();
    out.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    out
}

fn dirs(path: &str) -> Option<u64> {
    Some(std::fs::read_dir(path).ok()?.count() as u64)
}

#[cfg(target_os = "linux")]
fn lines_starting(path: &str, prefix: &str) -> Option<u64> {
    let text = std::fs::read(path).ok()?;
    let needle = format!("\n{prefix}");
    Some(
        memchr::memmem::find_iter(&text, needle.as_bytes()).count() as u64
            + text.starts_with(prefix.as_bytes()) as u64,
    )
}

#[cfg(target_os = "linux")]
fn dpkg() -> Option<u64> {
    let text = std::fs::read("/var/lib/dpkg/status").ok()?;
    Some(memchr::memmem::find_iter(&text, b"Status: install ok installed").count() as u64)
}

#[cfg(target_os = "linux")]
fn xbps() -> Option<u64> {
    let dir = std::fs::read_dir("/var/db/xbps").ok()?;
    let plist = dir.flatten().map(|e| e.path()).find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("pkgdb-"))
    })?;
    let text = std::fs::read(plist).ok()?;
    Some(memchr::memmem::find_iter(&text, b"<string>installed</string>").count() as u64)
}

#[cfg(target_os = "linux")]
fn gentoo() -> Option<u64> {
    let categories = std::fs::read_dir("/var/db/pkg").ok()?;
    Some(
        categories
            .flatten()
            .filter_map(|c| std::fs::read_dir(c.path()).ok())
            .map(|d| d.count() as u64)
            .sum(),
    )
}

/// Apps and runtimes with an active deployment, leaving out the locale,
/// debug and source extensions `flatpak list` hides too.
#[cfg(target_os = "linux")]
fn flatpak(root: &Path) -> u64 {
    let subdirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p)
            .map(|d| {
                d.flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default()
    };
    ["app", "runtime"]
        .iter()
        .flat_map(|kind| subdirs(&root.join(kind)))
        .filter(|id| {
            let name = id.file_name().unwrap_or_default().to_string_lossy();
            ![".Locale", ".Debug", ".Sources"]
                .iter()
                .any(|s| name.ends_with(s))
        })
        .flat_map(|id| subdirs(&id))
        .flat_map(|arch| subdirs(&arch))
        .filter(|branch| branch.join("active").exists())
        .count() as u64
}

/// Counts are kept until the database they came from changes.
#[cfg(target_os = "linux")]
struct Cache {
    path: Option<PathBuf>,
    entries: HashMap<String, (String, u64)>,
    dirty: bool,
}

#[cfg(target_os = "linux")]
impl Cache {
    fn load() -> Cache {
        let path = crate::env::cache_dir().map(|d| d.join("packages"));
        let entries = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|text| {
                text.lines()
                    .filter_map(|l| {
                        let mut parts = l.splitn(3, ' ');
                        let name = parts.next()?.to_string();
                        let stamp = parts.next()?.to_string();
                        let count = parts.next()?.parse().ok()?;
                        Some((name, (stamp, count)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Cache {
            path,
            entries,
            dirty: false,
        }
    }

    fn get(&mut self, name: &str, db: &Path, count: impl FnOnce() -> Option<u64>) -> Option<u64> {
        let stamp = stamp(db)?;
        if let Some((s, n)) = self.entries.get(name) {
            if *s == stamp {
                return Some(*n);
            }
        }
        let n = count()?;
        self.entries.insert(name.to_string(), (stamp, n));
        self.dirty = true;
        Some(n)
    }

    fn save(&self) {
        let (true, Some(path)) = (self.dirty, &self.path) else {
            return;
        };
        let text: String = self
            .entries
            .iter()
            .map(|(name, (stamp, n))| format!("{name} {stamp} {n}\n"))
            .collect();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, text);
    }
}

/// Modification time and size of a file and its SQLite write-ahead log.
#[cfg(target_os = "linux")]
fn stamp(path: &Path) -> Option<String> {
    let one = |p: &Path| -> Option<String> {
        let m = std::fs::metadata(p).ok()?;
        let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("{}.{}:{}", t.as_secs(), t.subsec_nanos(), m.len()))
    };
    let wal = PathBuf::from(format!("{}-wal", path.display()));
    Some(format!("{}/{}", one(path)?, one(&wal).unwrap_or_default()))
}

/// Rows in an SQLite table, read straight from the b-tree pages: the root
/// page comes from `sqlite_master`, then every leaf's cell count is summed.
/// Pages still in the write-ahead log are read from there.
#[cfg(target_os = "linux")]
fn sqlite_rows(path: &Path, table: &str) -> Option<u64> {
    let db = Db::open(path)?;
    let root = db.root_of(table)?;
    let mut rows = 0;
    let mut stack = vec![root];
    while let Some(page) = stack.pop() {
        let data = db.page(page)?;
        let h = if page == 1 { 100 } else { 0 };
        let cells = u16::from_be_bytes([data[h + 3], data[h + 4]]) as usize;
        match data[h] {
            13 => rows += cells as u64,
            5 => {
                for i in 0..cells {
                    let ptr =
                        u16::from_be_bytes([data[h + 12 + i * 2], data[h + 13 + i * 2]]) as usize;
                    stack.push(u32::from_be_bytes(data.get(ptr..ptr + 4)?.try_into().ok()?));
                }
                stack.push(u32::from_be_bytes(
                    data.get(h + 8..h + 12)?.try_into().ok()?,
                ));
            }
            _ => return None,
        }
    }
    Some(rows)
}

#[cfg(target_os = "linux")]
struct Db {
    file: File,
    page_size: usize,
    wal: Option<(File, HashMap<u32, u64>)>,
}

#[cfg(target_os = "linux")]
impl Db {
    fn open(path: &Path) -> Option<Db> {
        use std::os::unix::fs::FileExt;
        let file = File::open(path).ok()?;
        let mut header = [0u8; 100];
        file.read_exact_at(&mut header, 0).ok()?;
        if &header[..16] != b"SQLite format 3\0" {
            return None;
        }
        let page_size = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 65536,
            n => n as usize,
        };
        let wal = Self::wal(path, page_size);
        Some(Db {
            file,
            page_size,
            wal,
        })
    }

    /// The newest committed frame for each page in the `-wal` file.
    fn wal(path: &Path, page_size: usize) -> Option<(File, HashMap<u32, u64>)> {
        use std::os::unix::fs::FileExt;
        let file = File::open(format!("{}-wal", path.display())).ok()?;
        let len = file.metadata().ok()?.len();
        let mut header = [0u8; 32];
        file.read_exact_at(&mut header, 0).ok()?;
        let salts = &header[16..24];
        let mut frames = HashMap::new();
        let mut pending = Vec::new();
        let frame = 24 + page_size as u64;
        let mut at = 32;
        while at + frame <= len {
            let mut fh = [0u8; 24];
            file.read_exact_at(&mut fh, at).ok()?;
            if &fh[8..16] != salts {
                break;
            }
            pending.push((u32::from_be_bytes(fh[..4].try_into().ok()?), at + 24));
            if u32::from_be_bytes(fh[4..8].try_into().ok()?) != 0 {
                frames.extend(pending.drain(..));
            }
            at += frame;
        }
        (!frames.is_empty()).then_some((file, frames))
    }

    fn page(&self, n: u32) -> Option<Vec<u8>> {
        use std::os::unix::fs::FileExt;
        let mut buf = vec![0; self.page_size];
        match self
            .wal
            .as_ref()
            .and_then(|(f, map)| Some((f, *map.get(&n)?)))
        {
            Some((wal, at)) => wal.read_exact_at(&mut buf, at).ok()?,
            None => self
                .file
                .read_exact_at(&mut buf, (n as u64 - 1) * self.page_size as u64)
                .ok()?,
        }
        Some(buf)
    }

    /// `rootpage` of `table` from the schema table on page 1.
    fn root_of(&self, table: &str) -> Option<u32> {
        let mut stack = vec![1u32];
        while let Some(page) = stack.pop() {
            let data = self.page(page)?;
            let h = if page == 1 { 100 } else { 0 };
            let cells = u16::from_be_bytes([data[h + 3], data[h + 4]]) as usize;
            let kind = data[h];
            let start = h + if kind == 5 { 12 } else { 8 };
            for i in 0..cells {
                let ptr =
                    u16::from_be_bytes([data[start + i * 2], data[start + i * 2 + 1]]) as usize;
                if kind == 5 {
                    stack.push(u32::from_be_bytes(data.get(ptr..ptr + 4)?.try_into().ok()?));
                    continue;
                }
                let (_, a) = varint(&data, ptr)?;
                let (_, b) = varint(&data, a)?;
                if let Some((name, root)) = schema_row(&data, b) {
                    if name == table {
                        return Some(root);
                    }
                }
            }
            if kind == 5 {
                stack.push(u32::from_be_bytes(
                    data.get(h + 8..h + 12)?.try_into().ok()?,
                ));
            }
        }
        None
    }
}

#[cfg(target_os = "linux")]
fn varint(data: &[u8], mut at: usize) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for i in 0..9 {
        let b = *data.get(at)?;
        at += 1;
        if i == 8 {
            return Some(((v << 8) | b as u64, at));
        }
        v = (v << 7) | (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            return Some((v, at));
        }
    }
    None
}

/// `name` and `rootpage` from a `sqlite_master` record (type, name,
/// tbl_name, rootpage, sql).
#[cfg(target_os = "linux")]
fn schema_row(data: &[u8], at: usize) -> Option<(String, u32)> {
    let (header_len, mut p) = varint(data, at)?;
    let body_start = at + header_len as usize;
    let mut types = Vec::new();
    while p < body_start && types.len() < 4 {
        let (t, next) = varint(data, p)?;
        types.push(t);
        p = next;
    }
    let size = |t: u64| match t {
        0 | 8 | 9 => 0,
        1..=4 => t as usize,
        5 => 6,
        6 | 7 => 8,
        n => (n as usize - 12 - (n % 2) as usize) / 2,
    };
    let mut at = body_start;
    let mut fields = Vec::new();
    for &t in &types {
        fields.push((t, data.get(at..at + size(t))?));
        at += size(t);
    }
    let name = String::from_utf8(fields.get(1)?.1.to_vec()).ok()?;
    let (t, bytes) = *fields.get(3)?;
    let root = match t {
        8 => 0,
        9 => 1,
        _ => bytes.iter().fold(0u32, |v, &b| (v << 8) | b as u32),
    };
    Some((name, root))
}
