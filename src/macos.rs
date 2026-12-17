//! Desktop details macOS keeps in its preference files, and a few it only
//! tells through its frameworks.

use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};

use crate::desktop::Look;
use crate::modules::Vars;
use crate::plist::{self, Value};

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn prefs(name: &str) -> Option<Value> {
    plist::read(
        &home()?
            .join("Library/Preferences")
            .join(format!("{name}.plist")),
    )
}

pub fn look() -> Look {
    let global = prefs(".GlobalPreferences");
    let get = |key: &str| global.as_ref().and_then(|g| g.get(key));
    let mode = if get("AppleInterfaceStyleSwitchesAutomatically").and_then(Value::int) == Some(1) {
        "Auto"
    } else if get("AppleInterfaceStyle").and_then(Value::str) == Some("Dark") {
        "Dark"
    } else {
        "Light"
    };
    let accent = match get("AppleAccentColor").and_then(Value::int) {
        Some(-1) => "Graphite",
        Some(0) => "Red",
        Some(1) => "Orange",
        Some(2) => "Yellow",
        Some(3) => "Green",
        Some(4) => "Blue",
        Some(5) => "Purple",
        Some(6) => "Pink",
        _ => "Multicolor",
    };

    let access = prefs("com.apple.universalaccess");
    let scale = access
        .as_ref()
        .and_then(|a| a.get("mouseDriverCursorSize"))
        .and_then(Value::real)
        .unwrap_or(1.0);
    let custom = access
        .as_ref()
        .and_then(|a| a.get("cursorIsCustomized"))
        .and_then(Value::int)
        == Some(1);

    Look {
        theme: Some(format!("{mode} ({accent})")),
        // macOS doesn't let the interface font change.
        font: Some("SF Pro|13".into()),
        cursor: Some(if custom { "Custom" } else { "Default" }.into()),
        cursor_size: Some(format!("{}", (32.0 * scale).round())),
        wallpaper: wallpaper(),
        ..Look::default()
    }
}

/// The accent colour from System Settings; Multicolor draws in blue.
pub fn accent() -> Option<crate::style::Color> {
    let index =
        prefs(".GlobalPreferences").and_then(|g| g.get("AppleAccentColor").and_then(Value::int));
    let (r, g, b) = match index {
        Some(-1) => (0x8e, 0x8e, 0x93),
        Some(0) => (0xff, 0x3b, 0x30),
        Some(1) => (0xff, 0x95, 0x00),
        Some(2) => (0xff, 0xcc, 0x00),
        Some(3) => (0x34, 0xc7, 0x59),
        Some(5) => (0xaf, 0x52, 0xde),
        Some(6) => (0xff, 0x2d, 0x55),
        _ => (0x00, 0x7a, 0xff),
    };
    Some(crate::style::Color::Rgb(r, g, b))
}

/// The picture or built-in wallpaper chosen in System Settings (macOS 14 on).
fn wallpaper() -> Option<String> {
    let store = home()?.join("Library/Application Support/com.apple.wallpaper/Store/Index.plist");
    let index = plist::read(&store)?;
    let desktop = index
        .get("AllSpacesAndDisplays")
        .or_else(|| match index.get("Displays")? {
            Value::Dict(displays) => displays.first().map(|(_, v)| v),
            _ => None,
        })?
        .get("Desktop")?;
    let choice = desktop.get("Content")?.get("Choices")?.array().first()?;
    if let Some(url) = choice
        .get("Files")
        .and_then(|f| f.array().first())
        .and_then(|f| f.get("relative"))
        .and_then(Value::str)
    {
        return crate::desktop::file_name(url.trim_end_matches('/'));
    }
    let provider = choice.get("Provider")?.str()?.rsplit('.').next()?;
    let mut chars = provider.chars();
    Some(chars.next()?.to_uppercase().chain(chars).collect())
}

/// The font of the iTerm2 profile or Terminal.app window settings in use.
pub fn terminal_font() -> Option<(String, Option<String>)> {
    match std::env::var("TERM_PROGRAM").ok()?.as_str() {
        "iTerm.app" => {
            let iterm = prefs("com.googlecode.iterm2")?;
            let profiles = iterm.get("New Bookmarks")?.array();
            let wanted = std::env::var("ITERM_PROFILE").ok();
            let default = iterm.get("Default Bookmark Guid").and_then(Value::str);
            let profile = profiles
                .iter()
                .find(|p| {
                    wanted.is_some() && p.get("Name").and_then(Value::str) == wanted.as_deref()
                })
                .or_else(|| {
                    profiles
                        .iter()
                        .find(|p| p.get("Guid").and_then(Value::str) == default)
                })
                .or(profiles.first())?;
            let font = profile.get("Normal Font")?.str()?;
            let (name, size) = font.rsplit_once(' ').unwrap_or((font, ""));
            Some((
                name.to_string(),
                Some(size.to_string()).filter(|s| !s.is_empty()),
            ))
        }
        "Apple_Terminal" => {
            let terminal = prefs("com.apple.Terminal");
            let settings = terminal.as_ref().and_then(|t| {
                let name = t.get("Default Window Settings")?.str()?;
                t.get("Window Settings")?.get(name)
            });
            let Some(Value::Data(archive)) = settings.and_then(|s| s.get("Font")) else {
                return Some(("SF Mono".into(), Some("11".into())));
            };
            let objects = plist::archived(archive)?;
            let font = objects.iter().find(|o| o.get("NSName").is_some())?;
            let name = match font.get("NSName")? {
                Value::Uid(i) => objects.get(*i as usize)?.str()?.to_string(),
                v => v.str()?.to_string(),
            };
            let size = font
                .get("NSSize")
                .and_then(Value::real)
                .map(|s| format!("{s}"));
            Some((name, size))
        }
        _ => None,
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: *const c_void, kind: isize, out: *mut c_void) -> bool;
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        s: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFStringGetCString(s: *const c_void, buf: *mut c_char, size: isize, encoding: u32) -> bool;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSCopyExternalPowerAdapterDetails() -> *const c_void;
    fn IOPSGetTimeRemainingEstimate() -> f64;
}

const UTF8: u32 = 0x0800_0100;

fn power_adapter() -> Vec<Vars> {
    let details = unsafe { IOPSCopyExternalPowerAdapterDetails() };
    if details.is_null() {
        // -2 means unlimited: no battery to run from, so a desktop Mac.
        if unsafe { IOPSGetTimeRemainingEstimate() } == -2.0 {
            return Vec::new();
        }
        return vec![vec![("state", "Disconnected".into())]];
    }
    let mut v = vec![("state", "Connected".to_string())];
    unsafe {
        let key = CFStringCreateWithCString(std::ptr::null(), c"Watts".as_ptr(), UTF8);
        let watts = CFDictionaryGetValue(details, key);
        let mut n: i64 = 0;
        // 4 is kCFNumberSInt64Type.
        if !watts.is_null() && CFNumberGetValue(watts, 4, (&raw mut n).cast()) && n > 0 {
            v.push(("watts", n.to_string()));
        }
        CFRelease(key);
        CFRelease(details);
    }
    vec![v]
}

extern "C" {
    fn proc_listallpids(buffer: *mut c_void, size: i32) -> i32;
}

fn processes() -> Vec<Vars> {
    let mut pids = vec![0i32; 8192];
    let n = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    if n <= 0 {
        return Vec::new();
    }
    vec![vec![("count", n.to_string())]]
}

/// Users with a login session, from utmpx.
fn users() -> Vec<Vars> {
    let mut names = Vec::new();
    unsafe {
        libc::setutxent();
        loop {
            let entry = libc::getutxent();
            if entry.is_null() {
                break;
            }
            if (*entry).ut_type == libc::USER_PROCESS {
                let name = CStr::from_ptr((*entry).ut_user.as_ptr())
                    .to_string_lossy()
                    .into_owned();
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        libc::endutxent();
    }
    names.sort();
    if names.is_empty() {
        return Vec::new();
    }
    vec![vec![
        ("count", names.len().to_string()),
        ("names", names.join(", ")),
    ]]
}

/// A framework opened only when a module needs it, so it costs nothing otherwise.
struct Framework(*mut c_void);

impl Framework {
    fn open(path: &CStr) -> Option<Framework> {
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
        (!handle.is_null()).then_some(Framework(handle))
    }

    fn symbol<T>(&self, name: &CStr) -> Option<T> {
        let ptr = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy(&ptr) })
    }
}

#[repr(C)]
struct PropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

/// The default output device's name.
fn sound() -> Vec<Vars> {
    type GetData = unsafe extern "C" fn(
        u32,
        *const PropertyAddress,
        u32,
        *const c_void,
        *mut u32,
        *mut c_void,
    ) -> i32;
    let Some(audio) = Framework::open(c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio")
    else {
        return Vec::new();
    };
    let Some(get) = audio.symbol::<GetData>(c"AudioObjectGetPropertyData") else {
        return Vec::new();
    };
    let global = four(b"glob");
    let mut device = 0u32;
    let mut size = 4u32;
    let address = PropertyAddress {
        selector: four(b"dOut"),
        scope: global,
        element: 0,
    };
    // 1 is the system object.
    if unsafe {
        get(
            1,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut device).cast(),
        )
    } != 0
        || device == 0
    {
        return Vec::new();
    }
    let mut name: *const c_void = std::ptr::null();
    let mut size = std::mem::size_of::<*const c_void>() as u32;
    let address = PropertyAddress {
        selector: four(b"lnam"),
        scope: global,
        element: 0,
    };
    if unsafe {
        get(
            device,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut name).cast(),
        )
    } != 0
        || name.is_null()
    {
        return Vec::new();
    }
    let text = cf_string(name);
    unsafe { CFRelease(name) };
    match text {
        Some(name) => vec![vec![("name", name)]],
        None => Vec::new(),
    }
}

fn cf_string(s: *const c_void) -> Option<String> {
    let mut buf = [0 as c_char; 256];
    unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) }.then(|| {
        unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    })
}

/// The built-in display's brightness.
fn brightness() -> Vec<Vars> {
    type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
    type MainDisplay = unsafe extern "C" fn() -> u32;
    let Some(services) = Framework::open(
        c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices",
    ) else {
        return Vec::new();
    };
    let Some(graphics) =
        Framework::open(c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    else {
        return Vec::new();
    };
    let (Some(get), Some(main)) = (
        services.symbol::<Get>(c"DisplayServicesGetBrightness"),
        graphics.symbol::<MainDisplay>(c"CGMainDisplayID"),
    ) else {
        return Vec::new();
    };
    let mut level = 0f32;
    if unsafe { get(main(), &mut level) } != 0 {
        return Vec::new();
    }
    vec![vec![
        ("name", "Built-in".into()),
        ("percent", format!("{:.0}", level * 100.0)),
    ]]
}

/// Modules macOS answers in its own way.
pub fn module(name: &str) -> Option<Vec<Vars>> {
    Some(match name {
        "processes" => processes(),
        "users" => users(),
        "power_adapter" => power_adapter(),
        "sound" => sound(),
        "brightness" => brightness(),
        "bluetooth" => bluetooth(),
        "init" => vec![vec![("name", "launchd".into())]],
        _ => return None,
    })
}

fn bluetooth() -> Vec<Vars> {
    let Some(prefs) = plist::read(Path::new("/Library/Preferences/com.apple.Bluetooth.plist"))
    else {
        return Vec::new();
    };
    let Some(power) = prefs.get("ControllerPowerState").and_then(Value::int) else {
        return Vec::new();
    };
    vec![vec![(
        "state",
        if power == 1 { "On" } else { "Off" }.into(),
    )]]
}
