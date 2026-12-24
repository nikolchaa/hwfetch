//! What the Windows desktop knows about each screen that the scan doesn't.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::core::BOOL;
use windows_sys::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO as COLOR,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME as SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME as TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED as EDP,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL as DISPLAYPORT,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL as DISPLAYPORT_USB4,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI as DVI, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 as VGA,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI as HDMI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL as VIRTUAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED as USB,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL as INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS as LVDS,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST as MIRACAST,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED as EMBEDDED_UDI, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_PATH_TARGET_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows_sys::Win32::Foundation::{LPARAM, LUID, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE,
    MDT_EFFECTIVE_DPI,
};

use crate::modules::Vars;
use crate::windows::{edid, text};

/// The newer colour question, from Windows 11 24H2 on. The older one can't tell
/// HDR from wide colour.
const COLOR_2: i32 = 15;
const MODE_HDR: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: i32,
    bits: u32,
    mode: i32,
}

/// Values for the `display` module, by each display's name in the scan.
pub fn details() -> Vec<(String, Vars)> {
    let mut screens: Vec<(String, Vars)> = scales()
        .into_iter()
        .map(|(output, scale)| {
            let scaled = (scale != 1.0).then(|| ("scale", format!("{scale}x")));
            (output, scaled.into_iter().collect())
        })
        .collect();
    // Windows won't say this much over Remote Desktop.
    for path in active() {
        let (source, target) = (&path.sourceInfo, &path.targetInfo);
        let output = ask(SOURCE_NAME, source.adapterId, source.id)
            .map(|s: DISPLAYCONFIG_SOURCE_DEVICE_NAME| text(&s.viewGdiDeviceName));
        let screen = screens
            .iter_mut()
            .find(|(name, _)| Some(name) == output.as_ref());
        let Some((_, v)) = screen else { continue };

        let name = monitor(target).and_then(|path| name(&path));
        v.extend(name.map(|n| ("name", n)));
        v.extend(connection(target.outputTechnology).map(|c| ("connection", c.into())));
        if let Some((bits, hdr)) = color(target.adapterId, target.id) {
            v.push(("depth", bits.to_string()));
            v.extend(hdr.then(|| ("hdr", "HDR".into())));
        }
    }
    screens
}

/// The paths that open the screens built into this computer.
pub fn built_in() -> Vec<String> {
    active()
        .iter()
        .filter(|path| {
            [INTERNAL, EDP, EMBEDDED_UDI, LVDS].contains(&path.targetInfo.outputTechnology)
        })
        .filter_map(|path| monitor(&path.targetInfo))
        .collect()
}

/// The path that opens a screen.
fn monitor(target: &DISPLAYCONFIG_PATH_TARGET_INFO) -> Option<String> {
    let monitor: DISPLAYCONFIG_TARGET_DEVICE_NAME = ask(TARGET_NAME, target.adapterId, target.id)?;
    Some(text(&monitor.monitorDevicePath))
}

/// Every screen the desktop is on.
fn active() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    let (mut paths_len, mut modes_len) = (0u32, 0u32);
    let which = QDC_ONLY_ACTIVE_PATHS;
    if unsafe { GetDisplayConfigBufferSizes(which, &mut paths_len, &mut modes_len) } != 0 {
        return Vec::new();
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_len as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_len as usize];
    let queried = unsafe {
        QueryDisplayConfig(
            which,
            &mut paths_len,
            paths.as_mut_ptr(),
            &mut modes_len,
            modes.as_mut_ptr(),
            null_mut(),
        )
    };
    paths.truncate(if queried == 0 { paths_len as usize } else { 0 });
    paths
}

/// Fills in `T`, a request that starts with the header.
fn ask<T: Copy + Default>(kind: i32, adapter: LUID, id: u32) -> Option<T> {
    let mut request = T::default();
    let header = (&raw mut request).cast::<DISPLAYCONFIG_DEVICE_INFO_HEADER>();
    let answered = unsafe {
        *header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: kind,
            size: size_of::<T>() as u32,
            adapterId: adapter,
            id,
        };
        DisplayConfigGetDeviceInfo(header)
    };
    (answered == 0).then_some(request)
}

/// The bits per colour, and whether HDR is on.
fn color(adapter: LUID, id: u32) -> Option<(u32, bool)> {
    let (bits, hdr) = match ask::<ColorInfo2>(COLOR_2, adapter, id) {
        Some(c) => (c.bits, c.mode == MODE_HDR),
        None => {
            let c: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = ask(COLOR, adapter, id)?;
            // Bit 1 is on, and bit 2 means that's only wide colour.
            let flags = unsafe { c.Anonymous.value };
            (c.bitsPerColorChannel, flags & 0b110 == 0b010)
        }
    };
    (bits > 0).then_some((bits, hdr))
}

/// How a screen is plugged in. Windows often says only that a panel is built in.
fn connection(technology: i32) -> Option<&'static str> {
    Some(match technology {
        HDMI => "HDMI",
        DISPLAYPORT | DISPLAYPORT_USB4 => "DisplayPort",
        DVI => "DVI",
        VGA => "VGA",
        EDP => "eDP",
        LVDS => "LVDS",
        USB => "USB",
        MIRACAST => "Miracast",
        VIRTUAL => "Virtual",
        _ => return None,
    })
}

/// Each monitor's scaling. Windows tells a program that every screen is at
/// 96 dpi unless it follows scaling, so this does for a moment.
fn scales() -> Vec<(String, f64)> {
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        scales: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut same) = (0u32, 0u32);
        unsafe {
            if GetMonitorInfoW(monitor, (&raw mut info).cast()) != 0
                && GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) == 0
            {
                let scales = &mut *(scales as *mut Vec<(String, f64)>);
                scales.push((
                    text(&info.szDevice),
                    (f64::from(dpi) / 0.96).round() / 100.0,
                ));
            }
        }
        1
    }
    let mut scales = Vec::new();
    unsafe {
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE);
        EnumDisplayMonitors(null_mut(), null(), Some(each), (&raw mut scales) as LPARAM);
        SetThreadDpiAwarenessContext(before);
    }
    scales
}

/// A name for a monitor that has none meant for people: its model number, or
/// else the ID Windows files it under.
fn name(path: &str) -> Option<String> {
    let instance = instance(path)?;
    let id = instance.split('\\').nth(1)?;
    edid(&instance)
        .and_then(|edid| model_number(&edid))
        .or_else(|| (id != "Default_Monitor").then(|| id.to_string()))
}

/// `DISPLAY\BOE0B77\4&1b` for `\\?\DISPLAY#BOE0B77#4&1b#{e6f07b5f-…}`.
fn instance(path: &str) -> Option<String> {
    let (instance, _) = path.strip_prefix(r"\\?\")?.rsplit_once('#')?;
    Some(instance.replace('#', r"\"))
}

/// Laptop panels keep theirs as free text, after their maker's name.
fn model_number(edid: &[u8]) -> Option<String> {
    edid.get(54..126)?
        .chunks(18)
        .filter(|block| block[..4] == [0, 0, 0, 0xFE])
        .filter_map(|block| block[5..].split(|&b| b == b'\n').next())
        .filter(|text| text.iter().all(|b| matches!(b, b' '..=b'~')))
        .map(|text| String::from_utf8_lossy(text).trim().to_string())
        .rfind(|text| {
            text.contains(|c: char| c.is_ascii_digit())
                && text.contains(|c: char| c.is_ascii_alphabetic())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An EDID whose four blocks are these kinds and texts.
    fn edid_of(blocks: [(u8, &[u8]); 4]) -> Vec<u8> {
        let mut edid = vec![0u8; 128];
        for (i, (kind, text)) in blocks.into_iter().enumerate() {
            let block = &mut edid[54 + i * 18..][..18];
            block[3] = kind;
            block[5..].fill(b' ');
            block[5..5 + text.len()].copy_from_slice(text);
        }
        edid
    }

    #[test]
    fn model_numbers() {
        let named = |a: &[u8], b: &[u8]| {
            model_number(&edid_of([(0xFD, b""), (0x10, b""), (0xFE, a), (0xFE, b)]))
        };
        assert_eq!(
            named(b"LG Display\n", b"LP156WFC-SPD1").as_deref(),
            Some("LP156WFC-SPD1")
        );
        assert_eq!(
            named(b"NE160WUM-NX6\n", b"\n").as_deref(),
            Some("NE160WUM-NX6")
        );
        assert_eq!(named(b"BOE HF\n", b"\n"), None);
        assert_eq!(named(b"0FVK7\x80B156HAN", b"\x00\x41\x21\x96\n"), None);
        assert_eq!(model_number(&[0; 40]), None);
    }

    #[test]
    fn instances() {
        let path = r"\\?\DISPLAY#BOE0B77#4&1b&UID1#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(
            instance(path).as_deref(),
            Some(r"DISPLAY\BOE0B77\4&1b&UID1")
        );
        assert_eq!(instance(""), None);
    }
}
