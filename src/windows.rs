//! Desktop details Windows keeps in the registry and the shell.

use std::ffi::c_void;

use crate::desktop::Look;
use crate::modules::Vars;

type Hkey = *mut c_void;
const CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize as Hkey;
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

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg(key: &str, value: &str, flags: u32) -> Option<Vec<u8>> {
    let (key, value) = (wide(key), wide(value));
    let mut size = 0u32;
    let read = |data: *mut c_void, size: &mut u32| unsafe {
        RegGetValueW(
            CURRENT_USER,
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
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units).trim().to_string()
}

fn reg_str(key: &str, value: &str) -> Option<String> {
    Some(utf16(&reg(key, value, RRF_RT_REG_SZ)?)).filter(|s| !s.is_empty())
}

fn reg_u32(key: &str, value: &str) -> Option<u32> {
    let data = reg(key, value, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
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

/// The font of the Windows Terminal profile this runs in, or the console's.
pub fn terminal_font() -> Option<(String, Option<String>)> {
    if std::env::var_os("WT_SESSION").is_none() {
        let face = reg_str("Console", "FaceName")?;
        let px = reg_u32("Console", "FontSize")
            .map(|s| s >> 16)
            .filter(|&h| h > 0);
        return Some((face, px.map(|h| (h * 72 / 96).to_string())));
    }
    let local = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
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
    Some(match name {
        "processes" => processes(),
        "users" => users(),
        "power_adapter" => power_adapter(),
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
}
