use std::path::{Path, PathBuf};

pub fn user() -> Option<String> {
    ["USER", "LOGNAME", "USERNAME"]
        .iter()
        .find_map(|var| std::env::var(var).ok().filter(|v| !v.is_empty()))
}

pub fn host() -> Option<String> {
    #[cfg(target_os = "linux")]
    if let Ok(name) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        return Some(name.trim().to_string()).filter(|n| !n.is_empty());
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: the buffer is valid for its whole length.
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            return Some(String::from_utf8_lossy(&buf[..end]).into_owned());
        }
    }
    std::env::var("COMPUTERNAME").ok()
}

pub struct Shell {
    pub name: String,
    pub version: Option<String>,
}

pub fn shell() -> Option<Shell> {
    let path = PathBuf::from(std::env::var_os("SHELL")?);
    let name = path.file_name()?.to_string_lossy().into_owned();
    let version = shell_version(&path, &name);
    Some(Shell { name, version })
}

/// Asking the shell for its version means starting it, so the answer is
/// cached until the binary changes.
fn shell_version(path: &Path, name: &str) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let key = format!("{}\t{}\t{}", path.display(), mtime, meta.len());

    let cache = cache_dir().map(|dir| dir.join("shell"));
    if let Some(cached) = cache.as_ref().and_then(|c| std::fs::read_to_string(c).ok()) {
        if let Some((cached_key, version)) = cached.rsplit_once('\t') {
            if cached_key == key {
                return Some(version.trim().to_string()).filter(|v| !v.is_empty());
            }
        }
    }

    let flag = if name == "nu" { "-v" } else { "--version" };
    let output = std::process::Command::new(path).arg(flag).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let version = parse_version(&text)?;

    if let Some(cache) = cache {
        if let Some(dir) = cache.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(cache, format!("{key}\t{version}"));
    }
    Some(version)
}

/// The first token that starts with a digit and has a dot in it:
/// `zsh 5.9 (x86_64…)`, `GNU bash, version 5.2.37(1)-release`, `fish, version 3.7.1`.
fn parse_version(text: &str) -> Option<String> {
    let line = text.lines().next()?;
    line.split(|c: char| c.is_whitespace() || c == ',')
        .find(|t| t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.'))
        .map(|t| {
            t.chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect::<String>()
                .trim_end_matches('.')
                .to_string()
        })
}

pub fn cache_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir).join("hwfetch"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        Some(home.join("Library/Caches/hwfetch"))
    } else {
        Some(home.join(".cache/hwfetch"))
    }
}

pub fn desktop() -> (Option<String>, Option<String>) {
    if cfg!(target_os = "macos") {
        return (Some("Aqua".into()), None);
    }
    if cfg!(windows) {
        return (None, None);
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .or_else(|| std::env::var("DESKTOP_SESSION").ok())
        .and_then(|d| d.rsplit(':').next().map(str::to_string))
        .filter(|d| !d.is_empty());
    let session = match std::env::var("XDG_SESSION_TYPE").as_deref() {
        Ok("wayland") => Some("Wayland".to_string()),
        Ok("x11") => Some("X11".to_string()),
        Ok("tty") => Some("TTY".to_string()),
        _ if std::env::var_os("WAYLAND_DISPLAY").is_some() => Some("Wayland".to_string()),
        _ if std::env::var_os("DISPLAY").is_some() => Some("X11".to_string()),
        _ => None,
    };
    (desktop, session)
}

/// GNOME's full version is only on the session bus; Plasma writes its version
/// into the session file. Run off the main thread, next to the hardware scan.
#[cfg(unix)]
pub fn desktop_version() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktop = desktop.rsplit(':').next().unwrap_or_default();
    match desktop {
        "GNOME" => crate::dbus::string_property(
            "org.gnome.Shell",
            "/org/gnome/Shell",
            "org.gnome.Shell",
            "ShellVersion",
        ),
        "KDE" => [
            "/usr/share/wayland-sessions/plasma.desktop",
            "/usr/share/xsessions/plasma.desktop",
        ]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("X-KDE-PluginInfo-Version="))
                .map(|v| v.trim().to_string())
        }),
        _ => None,
    }
}

#[cfg(not(unix))]
pub fn desktop_version() -> Option<String> {
    None
}

pub fn terminal() -> Option<String> {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());

    if let Some(program) = var("TERM_PROGRAM") {
        return Some(match program.as_str() {
            "Apple_Terminal" => "Terminal".into(),
            "vscode" => "VS Code".into(),
            _ => program,
        });
    }
    let known = [
        ("WT_SESSION", "Windows Terminal"),
        ("KITTY_WINDOW_ID", "kitty"),
        ("ALACRITTY_WINDOW_ID", "Alacritty"),
        ("WEZTERM_EXECUTABLE", "WezTerm"),
        ("KONSOLE_VERSION", "Konsole"),
        ("GHOSTTY_RESOURCES_DIR", "Ghostty"),
        ("TERMUX_VERSION", "Termux"),
    ];
    if let Some((_, name)) = known.iter().find(|(v, _)| var(v).is_some()) {
        return Some(name.to_string());
    }
    parent_terminal().or_else(|| var("TERM"))
}

/// Walk up the process tree past shells and multiplexers to whatever started them.
#[cfg(target_os = "linux")]
fn parent_terminal() -> Option<String> {
    const SKIP: [&str; 12] = [
        "sh", "bash", "zsh", "fish", "nu", "dash", "ksh", "tcsh", "sudo", "su", "doas", "hwfetch",
    ];
    let mut pid = std::process::id();
    for _ in 0..8 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let ppid: u32 = stat.rsplit_once(") ")?.1.split(' ').nth(1)?.parse().ok()?;
        if ppid <= 1 {
            return None;
        }
        let comm = std::fs::read_to_string(format!("/proc/{ppid}/comm")).ok()?;
        let comm = comm.trim();
        if !SKIP.contains(&comm) && !comm.starts_with("tmux") && comm != "screen" {
            return Some(pretty_terminal(comm));
        }
        pid = ppid;
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn parent_terminal() -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn pretty_terminal(comm: &str) -> String {
    match comm {
        "gnome-terminal-" | "gnome-terminal" => "GNOME Terminal",
        "ptyxis-agent" | "ptyxis" => "Ptyxis",
        "kgx" => "Console",
        "konsole" => "Konsole",
        "xfce4-terminal" => "Xfce Terminal",
        "foot" | "footclient" => "foot",
        "sshd" | "sshd-session" => "SSH",
        other => other,
    }
    .to_string()
}

pub fn locale() -> Option<String> {
    ["LC_ALL", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}

pub struct LocalIp {
    pub interface: String,
    pub address: String,
    pub prefix: u32,
}

#[cfg(target_os = "linux")]
fn default_route() -> Option<String> {
    let table = std::fs::read_to_string("/proc/net/route").ok()?;
    table.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace();
        let interface = fields.next()?;
        (fields.next()? == "00000000").then(|| interface.to_string())
    })
}

#[cfg(all(unix, not(target_os = "linux")))]
fn default_route() -> Option<String> {
    None
}

/// The IPv4 address of the interface with the default route, or else the
/// first interface that is up and not loopback.
#[cfg(unix)]
pub fn local_ip() -> Option<LocalIp> {
    let routed = default_route();
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return None;
        }
        let mut found = None;
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            let flags = ifa.ifa_flags as i32;
            if ifa.ifa_addr.is_null()
                || (*ifa.ifa_addr).sa_family as i32 != libc::AF_INET
                || flags & libc::IFF_UP == 0
                || flags & libc::IFF_LOOPBACK != 0
            {
                continue;
            }
            let addr = &*(ifa.ifa_addr as *const libc::sockaddr_in);
            let ip = std::net::Ipv4Addr::from(u32::from_be(addr.sin_addr.s_addr));
            let prefix = if ifa.ifa_netmask.is_null() {
                32
            } else {
                let mask = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                u32::from_be(mask.sin_addr.s_addr).count_ones()
            };
            let interface = std::ffi::CStr::from_ptr(ifa.ifa_name)
                .to_string_lossy()
                .into_owned();
            let preferred = routed.as_deref() == Some(interface.as_str());
            if found.is_none() || preferred {
                found = Some(LocalIp {
                    interface,
                    address: ip.to_string(),
                    prefix,
                });
            }
            if preferred {
                break;
            }
        }
        libc::freeifaddrs(list);
        found
    }
}

/// The first IPv4 address on an adapter that is up, preferring one with a
/// gateway, so a virtual switch does not win over the real connection.
#[cfg(windows)]
pub fn local_ip() -> Option<LocalIp> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
        GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    const LOOPBACK: u32 = 24;
    const BUFFER_OVERFLOW: u32 = 111;
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 16 * 1024u32;
    let mut buffer: Vec<u64>;
    loop {
        buffer = vec![0; size as usize / 8 + 1];
        let status = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET),
                flags,
                std::ptr::null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match status {
            0 => break,
            BUFFER_OVERFLOW => continue,
            _ => return None,
        }
    }

    let mut found: Vec<(bool, LocalIp)> = Vec::new();
    let mut adapter = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while let Some(a) = unsafe { adapter.as_ref() } {
        adapter = a.Next;
        if a.OperStatus != IfOperStatusUp || a.IfType == LOOPBACK {
            continue;
        }
        let Some(unicast) = (unsafe { a.FirstUnicastAddress.as_ref() }) else {
            continue;
        };
        let Some(addr) = (unsafe { (unicast.Address.lpSockaddr as *const SOCKADDR_IN).as_ref() })
        else {
            continue;
        };
        if addr.sin_family != AF_INET {
            continue;
        }
        let ip = std::net::Ipv4Addr::from(u32::from_be(unsafe { addr.sin_addr.S_un.S_addr }));
        let name = unsafe {
            let mut len = 0;
            while *a.FriendlyName.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(a.FriendlyName, len))
        };
        found.push((
            !a.FirstGatewayAddress.is_null(),
            LocalIp {
                interface: name,
                address: ip.to_string(),
                prefix: u32::from(unicast.OnLinkPrefixLength),
            },
        ));
    }
    let first_routed = found.iter().position(|(routed, _)| *routed).unwrap_or(0);
    (!found.is_empty()).then(|| found.swap_remove(first_routed).1)
}

#[cfg(not(any(unix, windows)))]
pub fn local_ip() -> Option<LocalIp> {
    None
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn shell_versions() {
        assert_eq!(
            parse_version("zsh 5.9 (x86_64-redhat-linux-gnu)").as_deref(),
            Some("5.9")
        );
        assert_eq!(
            parse_version("GNU bash, version 5.2.37(1)-release (x86_64-redhat-linux-gnu)")
                .as_deref(),
            Some("5.2.37")
        );
        assert_eq!(
            parse_version("fish, version 3.7.1").as_deref(),
            Some("3.7.1")
        );
        assert_eq!(parse_version("no version here"), None);
    }
}
