//! Modules that wait on something: a bus, a second sample, the network or a
//! graphics driver. They run on threads beside the hardware scan, and the
//! ones that take real time are left out of the default config.

use std::time::Duration;

use crate::config::Module;
use crate::modules::Vars;

pub type Probe = fn(&Module) -> Vec<Vars>;

pub const PROBES: &[(&str, Probe)] = &[
    ("media", media),
    ("wifi", wifi),
    ("terminal_font", terminal_font),
    ("cpu_usage", cpu_usage),
    ("disk_io", disk_io),
    ("net_io", net_io),
    ("public_ip", public_ip),
    ("weather", weather),
    ("vulkan", vulkan),
    ("opengl", opengl),
    ("opencl", opencl),
    ("terminal_theme", terminal_theme),
];

fn interval(m: &Module) -> Duration {
    Duration::from_millis(m.interval.unwrap_or(200))
}

#[cfg(unix)]
fn media(_: &Module) -> Vec<Vars> {
    use crate::dbus::{Bus, Kind, Value};
    let Some(mut bus) = Bus::connect(Kind::Session) else {
        return Vec::new();
    };
    let names = bus
        .call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "ListNames",
            &[],
        )
        .and_then(|mut v| v.pop());
    let Some(Value::Array(names)) = names else {
        return Vec::new();
    };
    let path = "/org/mpris/MediaPlayer2";
    let player_iface = "org.mpris.MediaPlayer2.Player";
    let mut players: Vec<(String, String)> = names
        .iter()
        .filter_map(Value::str)
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .filter_map(|n| {
            let status = bus.property(n, path, player_iface, "PlaybackStatus")?;
            Some((n.to_string(), status.str()?.to_string()))
        })
        .collect();
    players.sort_by_key(|(_, s)| s != "Playing");
    let Some((name, status)) = players.into_iter().next() else {
        return Vec::new();
    };
    let meta = bus.property(&name, path, player_iface, "Metadata");
    let field = |k: &str| -> Option<String> {
        match meta.as_ref()?.get(k)? {
            Value::Str(s) => Some(s.clone()),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(Value::str)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            _ => None,
        }
    };
    let player = bus
        .property(&name, path, "org.mpris.MediaPlayer2", "Identity")
        .and_then(|v| v.str().map(str::to_string))
        .unwrap_or_else(|| {
            name.trim_start_matches("org.mpris.MediaPlayer2.")
                .to_string()
        });
    let mut v = vec![("player", player), ("status", status)];
    for (k, key) in [
        ("title", "xesam:title"),
        ("artist", "xesam:artist"),
        ("album", "xesam:album"),
    ] {
        if let Some(val) = field(key).filter(|s| !s.is_empty()) {
            v.push((k, val));
        }
    }
    vec![v]
}

/// The active Wi-Fi network from NetworkManager, and its signal from the kernel.
#[cfg(unix)]
fn wifi(_: &Module) -> Vec<Vars> {
    use crate::dbus::{Bus, Kind};
    let Some(mut bus) = Bus::connect(Kind::System) else {
        return Vec::new();
    };
    let nm = "org.freedesktop.NetworkManager";
    let Some(active) = bus.property(
        nm,
        "/org/freedesktop/NetworkManager",
        nm,
        "ActiveConnections",
    ) else {
        return Vec::new();
    };
    let crate::dbus::Value::Array(paths) = active else {
        return Vec::new();
    };
    let iface = "org.freedesktop.NetworkManager.Connection.Active";
    for path in paths.iter().filter_map(|p| p.str()) {
        let kind = bus.property(nm, path, iface, "Type");
        if kind.as_ref().and_then(|k| k.str()) != Some("802-11-wireless") {
            continue;
        }
        let Some(ssid) = bus
            .property(nm, path, iface, "Id")
            .and_then(|v| v.str().map(str::to_string))
        else {
            continue;
        };
        let mut v = vec![("ssid", ssid)];
        let wireless = std::fs::read_to_string("/proc/net/wireless").unwrap_or_default();
        if let Some(line) = wireless.lines().nth(2) {
            let mut f = line.split_whitespace();
            v.push((
                "interface",
                f.next()
                    .unwrap_or_default()
                    .trim_end_matches(':')
                    .to_string(),
            ));
            if let Some(q) = f
                .nth(1)
                .and_then(|q| q.trim_end_matches('.').parse::<f64>().ok())
            {
                v.push(("signal", format!("{:.0}", q * 100.0 / 70.0)));
            }
        }
        return vec![v];
    }
    Vec::new()
}

#[cfg(unix)]
fn terminal_font(_: &Module) -> Vec<Vars> {
    crate::desktop::terminal_font()
        .map(|(name, size)| {
            let mut v = vec![("name", name)];
            if let Some(size) = size {
                v.push(("size", size));
            }
            vec![v]
        })
        .unwrap_or_default()
}

fn cpu_usage(m: &Module) -> Vec<Vars> {
    let sample = || -> Option<(u64, u64)> {
        let stat = std::fs::read_to_string("/proc/stat").ok()?;
        let f: Vec<u64> = stat
            .lines()
            .next()?
            .split_whitespace()
            .skip(1)
            .filter_map(|n| n.parse().ok())
            .collect();
        let idle = f.get(3)? + f.get(4).unwrap_or(&0);
        Some((f.iter().sum(), idle))
    };
    let Some((t0, i0)) = sample() else {
        return Vec::new();
    };
    std::thread::sleep(interval(m));
    let Some((t1, i1)) = sample() else {
        return Vec::new();
    };
    let busy = (t1 - t0).saturating_sub(i1 - i0) as f64;
    vec![vec![(
        "percent",
        format!("{:.0}", busy * 100.0 / (t1 - t0).max(1) as f64),
    )]]
}

fn rate(bytes: u64, over: Duration) -> String {
    let per_sec = bytes as f64 / over.as_secs_f64();
    match per_sec {
        b if b >= 1024.0 * 1024.0 => format!("{:.1} MiB/s", b / 1024.0 / 1024.0),
        b if b >= 1024.0 => format!("{:.1} KiB/s", b / 1024.0),
        b => format!("{b:.0} B/s"),
    }
}

/// Bytes read and written by whole disks, not their partitions.
fn disk_io(m: &Module) -> Vec<Vars> {
    let sample = || -> Option<(u64, u64)> {
        let text = std::fs::read_to_string("/proc/diskstats").ok()?;
        let mut sums = (0, 0);
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            let Some(name) = f.get(2) else { continue };
            if !std::path::Path::new("/sys/block")
                .join(name)
                .join("device")
                .exists()
            {
                continue;
            }
            sums.0 += f.get(5)?.parse::<u64>().ok()? * 512;
            sums.1 += f.get(9)?.parse::<u64>().ok()? * 512;
        }
        Some(sums)
    };
    let over = interval(m);
    let Some((r0, w0)) = sample() else {
        return Vec::new();
    };
    std::thread::sleep(over);
    let Some((r1, w1)) = sample() else {
        return Vec::new();
    };
    vec![vec![
        ("read", rate(r1 - r0, over)),
        ("write", rate(w1 - w0, over)),
    ]]
}

/// Traffic on the interface carrying the default route.
fn net_io(m: &Module) -> Vec<Vars> {
    let route = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let Some(iface) = route
        .lines()
        .skip(1)
        .find(|l| l.split_whitespace().nth(1) == Some("00000000"))
        .and_then(|l| l.split_whitespace().next())
        .map(str::to_string)
    else {
        return Vec::new();
    };
    let sample = || -> Option<(u64, u64)> {
        let dir = std::path::Path::new("/sys/class/net")
            .join(&iface)
            .join("statistics");
        let read = |f: &str| {
            std::fs::read_to_string(dir.join(f))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        Some((read("rx_bytes")?, read("tx_bytes")?))
    };
    let over = interval(m);
    let Some((r0, t0)) = sample() else {
        return Vec::new();
    };
    std::thread::sleep(over);
    let Some((r1, t1)) = sample() else {
        return Vec::new();
    };
    vec![vec![
        ("interface", iface.clone()),
        ("down", rate(r1 - r0, over)),
        ("up", rate(t1 - t0, over)),
    ]]
}

/// A plain HTTP GET with a timeout; HTTPS isn't needed for these services.
fn http_get(host: &str, path: &str, timeout: Duration) -> Option<String> {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    let addr = (host, 80).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: curl/8 hwfetch\r\nAccept: text/plain\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    http_body(&raw)
}

fn http_body(raw: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    if !head.split_whitespace().nth(1)?.starts_with('2') {
        return None;
    }
    let chunked = head.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    if !chunked {
        return Some(body.trim().to_string());
    }
    let mut out = String::new();
    let mut rest = body;
    loop {
        let (size, after) = rest.split_once("\r\n")?;
        let size = usize::from_str_radix(size.split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            break;
        }
        out.push_str(after.get(..size)?);
        rest = after.get(size + 2..)?;
    }
    Some(out.trim().to_string())
}

fn timeout(m: &Module) -> Duration {
    Duration::from_millis(m.timeout.unwrap_or(1000))
}

fn public_ip(m: &Module) -> Vec<Vars> {
    let url = m.url.as_deref().unwrap_or("http://ifconfig.me/ip");
    let Some((host, path)) = url
        .strip_prefix("http://")
        .map(|u| match u.split_once('/') {
            Some((h, p)) => (h.to_string(), format!("/{p}")),
            None => (u.to_string(), "/".into()),
        })
    else {
        return Vec::new();
    };
    http_get(&host, &path, timeout(m))
        .filter(|ip| ip.len() < 64 && !ip.contains(char::is_whitespace))
        .map(|ip| vec![vec![("ip", ip)]])
        .unwrap_or_default()
}

/// Current conditions from wttr.in, for `location` or wherever the IP is.
fn weather(m: &Module) -> Vec<Vars> {
    let location = m.location.as_deref().unwrap_or("").replace(' ', "+");
    let path = format!("/{location}?format=%C|%t|%l&m");
    let Some(body) = http_get("wttr.in", &path, timeout(m)) else {
        return Vec::new();
    };
    let mut parts = body.split('|');
    let (Some(cond), Some(temp)) = (parts.next(), parts.next()) else {
        return Vec::new();
    };
    let mut v = vec![
        ("condition", cond.trim().to_string()),
        ("temp", temp.trim().trim_start_matches('+').to_string()),
    ];
    if let Some(place) = parts.next().filter(|p| !p.trim().is_empty()) {
        v.push(("location", place.trim().to_string()));
    }
    vec![v]
}

#[cfg(unix)]
unsafe fn dlopen(names: &[&str]) -> Option<*mut libc::c_void> {
    names.iter().find_map(|n| {
        let c = std::ffi::CString::new(*n).ok()?;
        let h = libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        (!h.is_null()).then_some(h)
    })
}

#[cfg(unix)]
unsafe fn sym<T>(lib: *mut libc::c_void, name: &str) -> Option<T> {
    let c = std::ffi::CString::new(name).ok()?;
    let p = libc::dlsym(lib, c.as_ptr());
    (!p.is_null()).then(|| std::mem::transmute_copy(&p))
}

#[cfg(windows)]
unsafe fn dlopen(names: &[&str]) -> Option<*mut std::ffi::c_void> {
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
    names.iter().find_map(|n| {
        let wide: Vec<u16> = n.encode_utf16().chain(Some(0)).collect();
        let h = LoadLibraryW(wide.as_ptr());
        (!h.is_null()).then_some(h)
    })
}

#[cfg(windows)]
unsafe fn sym<T>(lib: *mut std::ffi::c_void, name: &str) -> Option<T> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    let c = std::ffi::CString::new(name).ok()?;
    let p = GetProcAddress(lib, c.as_ptr().cast())?;
    Some(std::mem::transmute_copy(&p))
}

fn c_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Each OpenCL platform, through the installed ICD loader.
fn opencl(_: &Module) -> Vec<Vars> {
    use std::ffi::c_void;
    type Platforms = unsafe extern "C" fn(u32, *mut *mut c_void, *mut u32) -> i32;
    type PlatformInfo =
        unsafe extern "C" fn(*mut c_void, u32, usize, *mut c_void, *mut usize) -> i32;
    unsafe {
        let Some(lib) = dlopen(&[
            "libOpenCL.so.1",
            "libOpenCL.so",
            "/System/Library/Frameworks/OpenCL.framework/OpenCL",
            "OpenCL.dll",
        ]) else {
            return Vec::new();
        };
        let (Some(platforms), Some(info)) = (
            sym::<Platforms>(lib, "clGetPlatformIDs"),
            sym::<PlatformInfo>(lib, "clGetPlatformInfo"),
        ) else {
            return Vec::new();
        };
        let mut n = 0u32;
        if platforms(0, std::ptr::null_mut(), &mut n) != 0 || n == 0 {
            return Vec::new();
        }
        let mut ids = vec![std::ptr::null_mut(); n as usize];
        if platforms(n, ids.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return Vec::new();
        }
        ids.into_iter()
            .filter_map(|id| {
                let text = |param: u32| {
                    let mut buf = [0u8; 256];
                    (info(
                        id,
                        param,
                        buf.len(),
                        buf.as_mut_ptr().cast(),
                        std::ptr::null_mut(),
                    ) == 0)
                        .then(|| c_str(&buf).trim().to_string())
                };
                // CL_PLATFORM_NAME, then CL_PLATFORM_VERSION: "OpenCL 3.0 <vendor text>".
                let mut v = vec![("name", text(0x0902)?)];
                if let Some(version) = text(0x0901) {
                    if let Some(number) = version.split_whitespace().nth(1) {
                        v.push(("version", number.to_string()));
                    }
                }
                Some(v)
            })
            .collect()
    }
}

/// The terminal's own foreground and background, asked for with OSC 10
/// and 11. A device attributes query goes last: every terminal answers it,
/// so the wait ends there instead of at the timeout when the colours aren't
/// supported.
#[cfg(unix)]
fn terminal_theme(m: &Module) -> Vec<Vars> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    if unsafe { libc::isatty(libc::STDOUT_FILENO) } == 0 {
        return Vec::new();
    }
    let Ok(mut tty) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    else {
        return Vec::new();
    };
    let fd = tty.as_raw_fd();
    let mut saved: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut saved) } != 0 {
        return Vec::new();
    }
    let mut raw = saved;
    raw.c_lflag &= !(libc::ICANON | libc::ECHO);
    raw.c_cc[libc::VMIN] = 0;
    raw.c_cc[libc::VTIME] = 0;
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) };

    let deadline = std::time::Instant::now() + Duration::from_millis(m.timeout.unwrap_or(200));
    let mut reply = Vec::new();
    if tty
        .write_all(b"\x1b]10;?\x1b\\\x1b]11;?\x1b\\\x1b[c")
        .is_ok()
    {
        while !answered(&reply) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let mut poll = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if left.is_zero() || unsafe { libc::poll(&mut poll, 1, left.as_millis() as i32) } <= 0 {
                break;
            }
            let mut buf = [0u8; 256];
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            reply.extend_from_slice(&buf[..n as usize]);
        }
    }
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &saved) };

    let text = String::from_utf8_lossy(&reply);
    let (Some(fg), Some(bg)) = (osc_color(&text, "10"), osc_color(&text, "11")) else {
        return Vec::new();
    };
    let luma = 0.2126 * bg[0] as f64 + 0.7152 * bg[1] as f64 + 0.0722 * bg[2] as f64;
    let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
    vec![vec![
        ("fg", hex(fg)),
        ("bg", hex(bg)),
        ("mode", if luma < 128.0 { "Dark" } else { "Light" }.into()),
    ]]
}

/// Whether the device attributes reply, `ESC [ ? ... c`, has come in.
#[cfg(unix)]
fn answered(reply: &[u8]) -> bool {
    reply
        .windows(3)
        .position(|w| w == b"\x1b[?")
        .is_some_and(|i| reply[i..].contains(&b'c'))
}

/// `ESC ] 10 ; rgb:ffff/ffff/ffff` with 1 to 4 hex digits a channel.
#[cfg(any(unix, test))]
fn osc_color(reply: &str, code: &str) -> Option<[u8; 3]> {
    let start = reply.find(&format!("\x1b]{code};rgb:"))? + code.len() + 7;
    let body: String = reply[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit() || *c == '/')
        .collect();
    let mut channels = body.split('/').map(|h| {
        let max = (1u64 << (4 * h.len().clamp(1, 4))) - 1;
        u64::from_str_radix(h, 16).map(|v| (v * 255 / max) as u8)
    });
    Some([
        channels.next()?.ok()?,
        channels.next()?.ok()?,
        channels.next()?.ok()?,
    ])
}

/// Each line a shell command prints, for `[module.<name>]` tables with a
/// `command`. It runs beside the scan and is given up on after `timeout`.
pub fn command(m: &Module) -> Vec<Vars> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Some(line) = m.command.as_deref() else {
        return Vec::new();
    };
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", line]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", line]);
        c
    };
    let Ok(mut child) = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let Some(mut stdout) = child.stdout.take() else {
        return Vec::new();
    };
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let timeout = Duration::from_millis(m.timeout.unwrap_or(1000));
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(1)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    }
    reader
        .join()
        .unwrap_or_default()
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(|l| vec![("output", l.to_string())])
        .collect()
}

/// Each Vulkan device with its API version and driver, by loading the
/// system's loader at run time.
fn vulkan(_: &Module) -> Vec<Vars> {
    use std::ffi::c_void;
    type GetProc = unsafe extern "C" fn(*mut c_void, *const i8) -> *mut c_void;
    type Create = unsafe extern "C" fn(*const InstanceInfo, *const c_void, *mut *mut c_void) -> i32;
    type Enumerate = unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
    type Props2 = unsafe extern "C" fn(*mut c_void, *mut Properties2);
    type Destroy = unsafe extern "C" fn(*mut c_void, *const c_void);

    #[repr(C)]
    struct InstanceInfo {
        s_type: u32,
        next: *const c_void,
        flags: u32,
        app: *const AppInfo,
        layers: u32,
        layer_names: *const *const i8,
        extensions: u32,
        extension_names: *const *const i8,
    }
    #[repr(C)]
    struct AppInfo {
        s_type: u32,
        next: *const c_void,
        app_name: *const i8,
        app_version: u32,
        engine_name: *const i8,
        engine_version: u32,
        api_version: u32,
    }
    #[repr(C)]
    struct DriverProps {
        s_type: u32,
        next: *mut c_void,
        driver_id: u32,
        name: [u8; 256],
        info: [u8; 256],
        conformance: [u8; 4],
    }
    #[repr(C)]
    struct Properties2 {
        s_type: u32,
        next: *mut c_void,
        // VkPhysicalDeviceProperties is 824 bytes; only its head is read.
        props: [u8; 1024],
    }

    unsafe {
        let Some(lib) = dlopen(&[
            "libvulkan.so.1",
            "libvulkan.so",
            "libvulkan.1.dylib",
            "vulkan-1.dll",
        ]) else {
            return Vec::new();
        };
        let Some(get): Option<GetProc> = sym(lib, "vkGetInstanceProcAddr") else {
            return Vec::new();
        };
        let proc = |inst: *mut c_void, name: &str| -> *mut c_void {
            let c = std::ffi::CString::new(name).unwrap_or_default();
            get(inst, c.as_ptr())
        };
        let create = proc(std::ptr::null_mut(), "vkCreateInstance");
        if create.is_null() {
            return Vec::new();
        }
        let create: Create = std::mem::transmute(create);
        let app = AppInfo {
            s_type: 0,
            next: std::ptr::null(),
            app_name: c"hwfetch".as_ptr(),
            app_version: 0,
            engine_name: std::ptr::null(),
            engine_version: 0,
            api_version: 1 << 22 | 1 << 12,
        };
        let info = InstanceInfo {
            s_type: 1,
            next: std::ptr::null(),
            flags: 0,
            app: &app,
            layers: 0,
            layer_names: std::ptr::null(),
            extensions: 0,
            extension_names: std::ptr::null(),
        };
        let mut instance = std::ptr::null_mut();
        if create(&info, std::ptr::null(), &mut instance) != 0 {
            return Vec::new();
        }
        let enumerate: Enumerate =
            std::mem::transmute(proc(instance, "vkEnumeratePhysicalDevices"));
        let props2: Props2 = std::mem::transmute(proc(instance, "vkGetPhysicalDeviceProperties2"));
        let destroy: Destroy = std::mem::transmute(proc(instance, "vkDestroyInstance"));
        let mut count = 0;
        enumerate(instance, &mut count, std::ptr::null_mut());
        let mut devices = vec![std::ptr::null_mut(); count as usize];
        enumerate(instance, &mut count, devices.as_mut_ptr());
        let version = |v: u32| format!("{}.{}.{}", v >> 22 & 0x7f, v >> 12 & 0x3ff, v & 0xfff);
        let out = devices
            .iter()
            .map(|&dev| {
                let mut driver = DriverProps {
                    s_type: 1000196000,
                    next: std::ptr::null_mut(),
                    driver_id: 0,
                    name: [0; 256],
                    info: [0; 256],
                    conformance: [0; 4],
                };
                let mut p = Properties2 {
                    s_type: 1000059001,
                    next: &mut driver as *mut _ as *mut c_void,
                    props: [0; 1024],
                };
                props2(dev, &mut p);
                let api = u32::from_le_bytes(p.props[0..4].try_into().unwrap_or_default());
                let mut v = vec![
                    ("device", c_str(&p.props[20..276])),
                    ("api", version(api)),
                    ("driver", c_str(&driver.name)),
                ];
                let detail = c_str(&driver.info);
                if !detail.is_empty() {
                    v.push(("driver_info", detail));
                }
                v
            })
            .collect();
        destroy(instance, std::ptr::null());
        out
    }
}

/// The OpenGL version and renderer from a surfaceless EGL context.
#[cfg(target_os = "linux")]
fn opengl(_: &Module) -> Vec<Vars> {
    use std::ffi::c_void;
    type GetDisplay = unsafe extern "C" fn(u32, *mut c_void, *const isize) -> *mut c_void;
    type Init = unsafe extern "C" fn(*mut c_void, *mut i32, *mut i32) -> u32;
    type Bind = unsafe extern "C" fn(u32) -> u32;
    type CreateCtx =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const i32) -> *mut c_void;
    type MakeCurrent =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;
    type GetProc = unsafe extern "C" fn(*const i8) -> *mut c_void;
    type Terminate = unsafe extern "C" fn(*mut c_void) -> u32;
    type GetString = unsafe extern "C" fn(u32) -> *const i8;

    unsafe {
        let Some(egl) = dlopen(&["libEGL.so.1", "libEGL.so"]) else {
            return Vec::new();
        };
        let get_display: Option<GetDisplay> = sym(egl, "eglGetPlatformDisplay");
        let init: Option<Init> = sym(egl, "eglInitialize");
        let bind: Option<Bind> = sym(egl, "eglBindAPI");
        let create: Option<CreateCtx> = sym(egl, "eglCreateContext");
        let make_current: Option<MakeCurrent> = sym(egl, "eglMakeCurrent");
        let get_proc: Option<GetProc> = sym(egl, "eglGetProcAddress");
        let terminate: Option<Terminate> = sym(egl, "eglTerminate");
        let (
            Some(get_display),
            Some(init),
            Some(bind),
            Some(create),
            Some(make_current),
            Some(get_proc),
            Some(terminate),
        ) = (
            get_display,
            init,
            bind,
            create,
            make_current,
            get_proc,
            terminate,
        )
        else {
            return Vec::new();
        };
        const SURFACELESS: u32 = 0x31DD;
        const OPENGL_API: u32 = 0x30A2;
        let display = get_display(SURFACELESS, std::ptr::null_mut(), std::ptr::null());
        if display.is_null() || init(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        if bind(OPENGL_API) != 0 {
            let attrs = [0x3038i32];
            let ctx = create(
                display,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                attrs.as_ptr(),
            );
            if !ctx.is_null()
                && make_current(display, std::ptr::null_mut(), std::ptr::null_mut(), ctx) != 0
            {
                let gl = get_proc(c"glGetString".as_ptr());
                if !gl.is_null() {
                    let gl: GetString = std::mem::transmute(gl);
                    let s = |e: u32| {
                        let p = gl(e);
                        (!p.is_null())
                            .then(|| std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned())
                    };
                    let mut v = Vec::new();
                    for (k, e) in [
                        ("version", 0x1F02),
                        ("renderer", 0x1F01),
                        ("vendor", 0x1F00),
                        ("glsl", 0x8B8C),
                    ] {
                        if let Some(val) = s(e) {
                            v.push((k, val));
                        }
                    }
                    out.push(v);
                }
            }
        }
        terminate(display);
        out
    }
}

#[cfg(not(unix))]
fn media(_: &Module) -> Vec<Vars> {
    Vec::new()
}
#[cfg(windows)]
fn wifi(_: &Module) -> Vec<Vars> {
    crate::windows::wifi()
}
#[cfg(windows)]
fn terminal_font(_: &Module) -> Vec<Vars> {
    crate::windows::terminal_font()
        .map(|(name, size)| {
            let mut v = vec![("name", name)];
            if let Some(size) = size {
                v.push(("size", size));
            }
            vec![v]
        })
        .unwrap_or_default()
}
#[cfg(not(target_os = "linux"))]
fn opengl(_: &Module) -> Vec<Vars> {
    Vec::new()
}
#[cfg(not(unix))]
fn terminal_theme(_: &Module) -> Vec<Vars> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_colours() {
        let reply = "\x1b]10;rgb:c0c0/caca/f5f5\x1b\\\x1b]11;rgb:1a/1b/26\x07\x1b[?62;22c";
        assert_eq!(osc_color(reply, "10"), Some([0xc0, 0xca, 0xf5]));
        assert_eq!(osc_color(reply, "11"), Some([0x1a, 0x1b, 0x26]));
        assert_eq!(osc_color(reply, "12"), None);
    }

    #[test]
    fn http_bodies() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n1.2.3.4\n";
        assert_eq!(http_body(plain).as_deref(), Some("1.2.3.4"));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nSunn\r\n9\r\ny|+5\xc2\xb0C|X\r\n0\r\n\r\n";
        assert_eq!(http_body(chunked).as_deref(), Some("Sunny|+5°C|X"));
        assert_eq!(http_body(b"HTTP/1.1 404 Not Found\r\n\r\nnope"), None);
    }

    #[test]
    fn rates() {
        assert_eq!(rate(2048, Duration::from_secs(1)), "2.0 KiB/s");
        assert_eq!(rate(0, Duration::from_millis(200)), "0 B/s");
    }
}
