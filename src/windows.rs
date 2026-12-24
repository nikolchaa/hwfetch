//! Desktop details Windows keeps in the registry and the shell.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};

use crate::desktop::Look;
use crate::env::{shell_version, Shell};
use crate::modules::Vars;

use windows_sys::Win32::Foundation::FILETIME;

type Hkey = *mut c_void;
const CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize as Hkey;
const LOCAL_MACHINE: Hkey = 0x8000_0002u32 as i32 as isize as Hkey;
const RRF_RT_REG_SZ: u32 = 0x2;
const RRF_RT_REG_BINARY: u32 = 0x8;
const RRF_RT_REG_DWORD: u32 = 0x10;

// Through the API set, which kernelbase already serves, so advapi32 and the
// DLLs it pulls in never load.
#[link(name = "api-ms-win-core-registry-l1-1-0", kind = "raw-dylib")]
extern "system" {
    fn RegGetValueW(
        key: Hkey,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> u32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The text before the first NUL.
pub fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end]).trim().to_string()
}

fn reg(root: Hkey, key: &str, value: &str, flags: u32) -> Option<Vec<u8>> {
    let (key, value) = (wide(key), wide(value));
    let mut size = 0u32;
    let read = |data: *mut c_void, size: &mut u32| unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            flags,
            std::ptr::null_mut(),
            data,
            size,
        )
    };
    if read(std::ptr::null_mut(), &mut size) != 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    if read(data.as_mut_ptr().cast(), &mut size) != 0 {
        return None;
    }
    data.truncate(size as usize);
    Some(data)
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    text(&units)
}

fn reg_str(key: &str, value: &str) -> Option<String> {
    Some(utf16(&reg(CURRENT_USER, key, value, RRF_RT_REG_SZ)?)).filter(|s| !s.is_empty())
}

fn reg_u32(key: &str, value: &str) -> Option<u32> {
    let data = reg(CURRENT_USER, key, value, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
}

/// What a monitor says about itself, by its device instance.
pub fn edid(instance: &str) -> Option<Vec<u8>> {
    let key = format!(r"SYSTEM\CurrentControlSet\Enum\{instance}\Device Parameters");
    reg(LOCAL_MACHINE, &key, "EDID", RRF_RT_REG_BINARY)
}

fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub fn look() -> Look {
    const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes";
    let light = |value| reg_u32(&format!(r"{THEMES}\Personalize"), value).map(|v| v != 0);
    let mode = match (light("AppsUseLightTheme"), light("SystemUsesLightTheme")) {
        (Some(apps), Some(system)) if apps != system => Some(if apps {
            "Light, dark taskbar"
        } else {
            "Dark, light taskbar"
        }),
        (Some(apps), _) => Some(if apps { "Light" } else { "Dark" }),
        _ => None,
    };
    let name = match reg_str(THEMES, "CurrentTheme").as_deref().map(file_stem) {
        None | Some("aero" | "dark") => "Windows".to_string(),
        Some(stem) if stem.eq_ignore_ascii_case("custom") => "Custom".to_string(),
        Some(stem) => {
            let mut chars = stem.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_uppercase()
                    .chain(chars)
                    .collect::<String>()
                    .replace('-', " ")
            })
        }
    };

    // A LOGFONTW: the height at 96 dpi first, the face name from byte 28.
    let font = reg(
        CURRENT_USER,
        r"Control Panel\Desktop\WindowMetrics",
        "MessageFont",
        RRF_RT_REG_BINARY,
    )
    .filter(|f| f.len() >= 92)
    .map(|f| {
        let height = i32::from_le_bytes([f[0], f[1], f[2], f[3]]).unsigned_abs();
        format!("{}|{}", utf16(&f[28..92]), height * 72 / 96)
    });

    let cursor = reg_str(r"Control Panel\Cursors", "").unwrap_or_else(|| "Windows Default".into());
    let cursor_size = reg_u32(r"Control Panel\Cursors", "CursorBaseSize").unwrap_or(32);

    let spotlight = reg_u32(
        r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings",
        "EnabledState",
    ) == Some(1);
    let wallpaper = if spotlight {
        Some("Windows Spotlight".to_string())
    } else {
        reg_str(r"Control Panel\Desktop", "WallPaper")
            .filter(|p| !p.ends_with("TranscodedWallpaper"))
            .or_else(|| {
                reg_str(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers",
                    "BackgroundHistoryPath0",
                )
            })
            .map(|p| p.rsplit(['\\', '/']).next().unwrap_or(&p).to_string())
    };

    Look {
        theme: Some(match mode {
            Some(mode) => format!("{name} ({mode})"),
            None => name,
        }),
        font,
        cursor: Some(cursor),
        cursor_size: Some(cursor_size.to_string()),
        wallpaper,
        ..Look::default()
    }
}

/// The accent colour from Personalization, stored as 0xAABBGGRR.
pub fn accent() -> Option<crate::style::Color> {
    let v = reg_u32(r"Software\Microsoft\Windows\DWM", "AccentColor")?;
    Some(crate::style::Color::Rgb(
        v as u8,
        (v >> 8) as u8,
        (v >> 16) as u8,
    ))
}

/// The shell this was run from.
pub fn shell() -> Option<Shell> {
    ancestors().find_map(|path| {
        let name = path.file_stem()?.to_str()?.to_lowercase();
        let (name, version) = match name.as_str() {
            "powershell" | "powershell_ise" => ("PowerShell", powershell_version()),
            "pwsh" => ("PowerShell", file_version(&path)),
            "cmd" => ("cmd", None),
            "bash" | "dash" | "elvish" | "fish" | "ksh" | "nu" | "sh" | "tcsh" | "zsh" => {
                (name.as_str(), shell_version(&path, &name))
            }
            _ => return None,
        };
        Some(Shell {
            name: name.to_string(),
            version,
        })
    })
}

/// The programs this was started from, the nearest first.
fn ancestors() -> impl Iterator<Item = PathBuf> {
    std::iter::successors(process(std::process::id()), |child| {
        // Once a parent has ended, its ID can go to a newer process.
        process(parent(child)?).filter(|parent| started(parent) <= started(child))
    })
    .skip(1)
    .take(8)
    .filter_map(|process| program(&process))
}

/// A process, opened only to ask about it.
fn process(id: u32) -> Option<OwnedHandle> {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    (!process.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(process) })
}

fn parent(process: &OwnedHandle) -> Option<u32> {
    use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows_sys::Win32::System::Threading::PROCESS_BASIC_INFORMATION;
    let mut about = PROCESS_BASIC_INFORMATION::default();
    let status = unsafe {
        NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessBasicInformation,
            (&raw mut about).cast(),
            std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
            std::ptr::null_mut(),
        )
    };
    (status == 0).then_some(about.InheritedFromUniqueProcessId as u32)
}

fn started(process: &OwnedHandle) -> u64 {
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    unsafe { GetProcessTimes(process.as_raw_handle(), start, end, kernel, user) };
    ticks(times[0])
}

/// The file a process runs.
fn program(process: &OwnedHandle) -> Option<PathBuf> {
    use windows_sys::Win32::System::Threading::QueryFullProcessImageNameW;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let found = unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    };
    (found != 0).then(|| text(&path).into())
}

/// Only its "5.1": after an update, the rest differs from what PowerShell says.
fn powershell_version() -> Option<String> {
    let key = r"SOFTWARE\Microsoft\PowerShell\3\PowerShellEngine";
    let version = utf16(&reg(
        LOCAL_MACHINE,
        key,
        "PowerShellVersion",
        RRF_RT_REG_SZ,
    )?);
    let mut parts = version.split('.');
    Some(format!("{}.{}", parts.next()?, parts.next()?))
}

/// The version written in a program's file.
fn file_version(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
    };
    let path = wide(path.to_str()?);
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    let mut info = vec![0u32; (size as usize).div_ceil(4)];
    let mut version: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let found = size > 0
        && unsafe {
            GetFileVersionInfoW(path.as_ptr(), 0, size, info.as_mut_ptr().cast()) != 0
                && VerQueryValueW(
                    info.as_ptr().cast(),
                    wide(r"\").as_ptr(),
                    &mut version,
                    &mut len,
                ) != 0
        };
    if !found || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    let version = unsafe { &*version.cast::<VS_FIXEDFILEINFO>() };
    let (high, low) = (version.dwProductVersionMS, version.dwProductVersionLS);
    Some(format!("{}.{}.{}", high >> 16, high & 0xFFFF, low >> 16))
}

/// The terminal by its window, for one that sets no variable: the console, or
/// Windows Terminal when Windows picked it for a program started elsewhere.
pub fn terminal() -> Option<String> {
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClassNameW, GA_ROOTOWNER};
    let console = unsafe { GetConsoleWindow() };
    if console.is_null() {
        return None;
    }
    let mut class = [0u16; 64];
    unsafe {
        // A terminal's window owns the stand-in that its programs get.
        let window = GetAncestor(console, GA_ROOTOWNER);
        GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
    }
    let name = match text(&class).as_str() {
        "ConsoleWindowClass" => "Windows Console",
        "CASCADIA_HOSTING_WINDOW_CLASS" => "Windows Terminal",
        _ => return None,
    };
    Some(name.into())
}

/// The font of the Windows Terminal profile this runs in, or the console's.
pub fn terminal_font() -> Option<(String, Option<String>)> {
    let terminal = crate::env::terminal()?;
    if terminal == "Windows Console" {
        // The console's stand-in for its default font, Consolas.
        let face = reg_str("Console", "FaceName").map(|f| {
            if f == "__DefaultTTFont__" {
                "Consolas".into()
            } else {
                f
            }
        })?;
        let px = reg_u32("Console", "FontSize")
            .map(|s| s >> 16)
            .filter(|&h| h > 0);
        return Some((face, px.map(|h| (h * 72 / 96).to_string())));
    }
    if terminal != "Windows Terminal" {
        return None;
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let settings = [
        r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json",
        r"Packages\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\LocalState\settings.json",
        r"Microsoft\Windows Terminal\settings.json",
    ]
    .iter()
    .find_map(|p| std::fs::read_to_string(local.join(p)).ok());
    let json: serde_json::Value = settings
        .and_then(|s| serde_json::from_str(&jsonc(&s)).ok())
        .unwrap_or_default();
    let profiles = &json["profiles"];
    let id = std::env::var("WT_PROFILE_ID").unwrap_or_default();
    let list = profiles["list"].as_array().or(profiles.as_array());
    let profile = list.into_iter().flatten().find(|p| {
        p["guid"]
            .as_str()
            .is_some_and(|g| g.eq_ignore_ascii_case(&id))
    });
    let get = |key: &str, legacy: &str| {
        [profile, Some(&profiles["defaults"])]
            .into_iter()
            .flatten()
            .find_map(|p| {
                let v = &p["font"][key];
                let v = if v.is_null() { &p[legacy] } else { v };
                (!v.is_null()).then(|| v.clone())
            })
    };
    let face = get("face", "fontFace")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "Cascadia Mono".into());
    let size = get("size", "fontSize")
        .and_then(|v| v.as_f64())
        .unwrap_or(12.0);
    Some((face, Some(size.to_string())))
}

/// JSON with comments and trailing commas, as Windows Terminal allows, made plain.
fn jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push(c);
                while let Some(s) = chars.next() {
                    out.push(s);
                    match s {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => {
                for s in chars.by_ref() {
                    if s == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for s in chars.by_ref() {
                    if last == '*' && s == '/' {
                        break;
                    }
                    last = s;
                }
            }
            ']' | '}' => {
                let kept = out.trim_end().len();
                if out[..kept].ends_with(',') {
                    out.truncate(kept - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Modules Windows answers in its own way.
pub fn module(name: &str) -> Option<Vec<Vars>> {
    use crate::devices::{inputs, Input};
    Some(match name {
        "processes" => processes(),
        "users" => users(),
        "power_adapter" => power_adapter(),
        "dns" => dns(),
        "sound" => sound(),
        "datetime" => datetime(),
        "terminal_size" => terminal_size(),
        "bluetooth" => crate::devices::bluetooth(),
        "brightness" => crate::devices::brightness(),
        "keyboard" => inputs(Input::Keyboard),
        "mouse" => inputs(Input::Mouse),
        "gamepad" => inputs(Input::Gamepad),
        "camera" => crate::devices::cameras(),
        _ => return None,
    })
}

fn power_adapter() -> Vec<Vars> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // 128: there's no battery, so no adapter worth a line either.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 || s.BatteryFlag & 128 != 0 {
        return Vec::new();
    }
    let state = match s.ACLineStatus {
        1 => "Connected",
        0 => "Disconnected",
        _ => return Vec::new(),
    };
    vec![vec![("state", state.into())]]
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// All processor time since startup, and how much of it was idle.
pub fn cpu_time() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [idle, kernel, user] = times.map(ticks);
    // Windows counts idle time as the kernel's too.
    Some((kernel + user, idle))
}

/// The index of the interface Windows would reach the internet through.
pub fn default_route() -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;
    let mut index = 0u32;
    let anywhere = u32::from_ne_bytes([1, 1, 1, 1]);
    (unsafe { GetBestInterface(anywhere, &mut index) } == 0).then_some(index)
}

/// An interface's name, traffic and so on.
pub fn interface(
    index: u32,
) -> Option<windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: index,
        ..Default::default()
    };
    (unsafe { GetIfEntry2(&mut row) } == 0).then_some(row)
}

/// The DNS servers Windows resolves with, IPv4 only.
pub fn dns() -> Vec<Vars> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetNetworkParams, FIXED_INFO_W2KSP1};
    let mut size = 0u32;
    unsafe { GetNetworkParams(std::ptr::null_mut(), &mut size) };
    if size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    let info = buf.as_mut_ptr().cast::<FIXED_INFO_W2KSP1>();
    if unsafe { GetNetworkParams(info, &mut size) } != 0 {
        return Vec::new();
    }
    let mut servers = Vec::new();
    let mut entry = unsafe { std::ptr::addr_of!((*info).DnsServerList) };
    while !entry.is_null() {
        let text = unsafe { &(*entry).IpAddress.String };
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let ip: String = text[..end].iter().map(|&b| b as u8 as char).collect();
        if !ip.is_empty() && !servers.contains(&ip) {
            servers.push(ip);
        }
        entry = unsafe { (*entry).Next };
    }
    if servers.is_empty() {
        return Vec::new();
    }
    vec![vec![("servers", servers.join(", "))]]
}

/// The connected Wi-Fi network. Recent Windows only answers when the
/// terminal has location access, so this can come back empty.
pub fn wifi() -> Vec<Vars> {
    use windows_sys::Win32::NetworkManagement::WiFi::{
        wlan_interface_state_connected, wlan_intf_opcode_current_connection, WlanCloseHandle,
        WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
        WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
    };
    let mut handle = std::ptr::null_mut();
    let mut version = 0u32;
    if unsafe { WlanOpenHandle(2, std::ptr::null(), &mut version, &mut handle) } != 0 {
        return Vec::new();
    }
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    let mut out = Vec::new();
    if unsafe { WlanEnumInterfaces(handle, std::ptr::null(), &mut list) } == 0 {
        let interfaces: &[WLAN_INTERFACE_INFO] = unsafe {
            std::slice::from_raw_parts(
                (*list).InterfaceInfo.as_ptr(),
                (*list).dwNumberOfItems as usize,
            )
        };
        for interface in interfaces
            .iter()
            .filter(|i| i.isState == wlan_interface_state_connected)
        {
            let mut size = 0u32;
            let mut data: *mut std::ffi::c_void = std::ptr::null_mut();
            let asked = unsafe {
                WlanQueryInterface(
                    handle,
                    &interface.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    std::ptr::null(),
                    &mut size,
                    &mut data,
                    std::ptr::null_mut(),
                )
            };
            if asked != 0 || data.is_null() {
                continue;
            }
            let attrs = unsafe { &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>() };
            let ssid = &attrs.wlanAssociationAttributes.dot11Ssid;
            let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
            let name = String::from_utf8_lossy(&ssid.ucSSID[..len]).into_owned();
            let description = utf16(unsafe {
                std::slice::from_raw_parts(
                    interface.strInterfaceDescription.as_ptr().cast::<u8>(),
                    interface.strInterfaceDescription.len() * 2,
                )
            });
            if !name.is_empty() {
                out.push(vec![
                    ("ssid", name),
                    (
                        "signal",
                        attrs
                            .wlanAssociationAttributes
                            .wlanSignalQuality
                            .to_string(),
                    ),
                    ("interface", description),
                ]);
            }
            unsafe { WlanFreeMemory(data) };
        }
        unsafe { WlanFreeMemory(list.cast()) };
    }
    unsafe { WlanCloseHandle(handle, std::ptr::null()) };
    out
}

/// The default output device's name, through the multimedia device COM API.
pub fn sound() -> Vec<Vars> {
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    // Only the vtable slots used here; the rest are placeholders.
    #[repr(C)]
    struct Unknown {
        query: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }
    #[repr(C)]
    struct Enumerator {
        base: Unknown,
        enum_endpoints: usize,
        default_endpoint: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32,
    }
    #[repr(C)]
    struct Device {
        base: Unknown,
        activate: usize,
        open_store: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
    }
    #[repr(C)]
    struct Store {
        base: Unknown,
        count: usize,
        at: usize,
        get_value:
            unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32,
    }
    #[repr(C)]
    struct PropertyKey {
        fmtid: GUID,
        pid: u32,
    }
    #[repr(C)]
    struct PropVariant {
        vt: u16,
        reserved: [u16; 3],
        value: *mut u16,
        extra: usize,
    }
    const ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IID_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const FRIENDLY_NAME: PropertyKey = PropertyKey {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    const VT_LPWSTR: u16 = 31;

    unsafe fn vtable<T>(object: *mut c_void) -> &'static T {
        unsafe { &**object.cast::<*const T>() }
    }

    unsafe {
        let init = CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        let mut name = None;
        let mut enumerator: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(
            &ENUMERATOR,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_ENUMERATOR,
            &mut enumerator,
        ) == 0
        {
            let mut device: *mut c_void = std::ptr::null_mut();
            // eRender, eConsole
            if (vtable::<Enumerator>(enumerator).default_endpoint)(enumerator, 0, 0, &mut device)
                == 0
            {
                let mut store: *mut c_void = std::ptr::null_mut();
                // STGM_READ
                if (vtable::<Device>(device).open_store)(device, 0, &mut store) == 0 {
                    let mut value: PropVariant = std::mem::zeroed();
                    if (vtable::<Store>(store).get_value)(store, &FRIENDLY_NAME, &mut value) == 0
                        && value.vt == VT_LPWSTR
                        && !value.value.is_null()
                    {
                        let len = (0..).take_while(|&i| *value.value.add(i) != 0).count();
                        name = Some(String::from_utf16_lossy(std::slice::from_raw_parts(
                            value.value,
                            len,
                        )));
                        CoTaskMemFree(value.value.cast());
                    }
                    (vtable::<Unknown>(store).release)(store);
                }
                (vtable::<Unknown>(device).release)(device);
            }
            (vtable::<Unknown>(enumerator).release)(enumerator);
        }
        if init >= 0 {
            CoUninitialize();
        }
        name.map(|n| vec![vec![("name", n)]]).unwrap_or_default()
    }
}

fn datetime() -> Vec<Vars> {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    vec![vec![
        ("year", t.wYear.to_string()),
        ("month", format!("{:02}", t.wMonth)),
        ("day", format!("{:02}", t.wDay)),
        ("hour", format!("{:02}", t.wHour)),
        ("minute", format!("{:02}", t.wMinute)),
        ("second", format!("{:02}", t.wSecond)),
        ("weekday", DAYS[t.wDayOfWeek as usize % 7].into()),
    ]]
}

fn terminal_size() -> Vec<Vars> {
    use windows_sys::Win32::System::Console::{
        GetConsoleScreenBufferInfo, GetStdHandle, CONSOLE_SCREEN_BUFFER_INFO, STD_OUTPUT_HANDLE,
    };
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    if unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) } == 0 {
        return Vec::new();
    }
    let w = info.srWindow;
    vec![vec![
        ("columns", (w.Right - w.Left + 1).to_string()),
        ("rows", (w.Bottom - w.Top + 1).to_string()),
    ]]
}

/// The user's locale, like `en-US`.
pub fn locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

pub fn tpm() -> Vec<Vars> {
    use windows_sys::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};
    let mut info: TPM_DEVICE_INFO = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<TPM_DEVICE_INFO>() as u32;
    if unsafe { Tbsi_GetDeviceInfo(size, (&raw mut info).cast()) } != 0 {
        return Vec::new();
    }
    let version = match info.tpmVersion {
        1 => "1.2",
        2 => "2.0",
        _ => return Vec::new(),
    };
    vec![vec![
        ("version", version.into()),
        ("state", "Present".into()),
    ]]
}

fn processes() -> Vec<Vars> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetPerformanceInfo, PERFORMANCE_INFORMATION,
    };
    let mut p: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
    p.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    if unsafe { K32GetPerformanceInfo(&mut p, p.cb) } == 0 {
        return Vec::new();
    }
    vec![vec![
        ("count", p.ProcessCount.to_string()),
        ("threads", p.ThreadCount.to_string()),
    ]]
}

fn users() -> Vec<Vars> {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName,
        WTS_SESSION_INFOW,
    };
    let mut sessions: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
    let mut count = 0u32;
    if unsafe { WTSEnumerateSessionsW(std::ptr::null_mut(), 0, 1, &mut sessions, &mut count) } == 0
    {
        return Vec::new();
    }
    let mut names: Vec<String> = unsafe { std::slice::from_raw_parts(sessions, count as usize) }
        .iter()
        .filter_map(|s| unsafe {
            let mut buf: *mut u16 = std::ptr::null_mut();
            let mut bytes = 0u32;
            if WTSQuerySessionInformationW(
                std::ptr::null_mut(),
                s.SessionId,
                WTSUserName,
                &mut buf,
                &mut bytes,
            ) == 0
            {
                return None;
            }
            let name = utf16(std::slice::from_raw_parts(buf.cast::<u8>(), bytes as usize));
            WTSFreeMemory(buf.cast());
            Some(name).filter(|n| !n.is_empty())
        })
        .collect();
    unsafe { WTSFreeMemory(sessions.cast()) };
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Vec::new();
    }
    vec![vec![
        ("count", names.len().to_string()),
        ("names", names.join(", ")),
    ]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonc_drops_comments_and_trailing_commas() {
        let text =
            "{\n  // a comment\n  \"a\": \"//not a comment\", /* block */\n  \"b\": [1, 2,],\n}";
        let v: serde_json::Value = serde_json::from_str(&jsonc(text)).unwrap();
        assert_eq!(v["a"], "//not a comment");
        assert_eq!(v["b"], serde_json::json!([1, 2]));
    }

    #[test]
    fn a_program_tells_its_version() {
        let cmd = std::env::var("ComSpec").unwrap();
        let version = file_version(Path::new(&cmd)).unwrap();
        assert!(version.starts_with("10.0."), "{version}");
    }
}
