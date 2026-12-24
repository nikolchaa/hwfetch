//! Devices as Windows knows them, from its Plug and Play manager.

use std::mem::{size_of, size_of_val};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW,
    CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES as EVER_SEEN,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT as IN_USE, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Display::{DISPLAYPOLICY_DC, DISPLAY_BRIGHTNESS};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_ContainerId, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName,
    DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId,
};
use windows_sys::Win32::Foundation::{CloseHandle, DEVPROPKEY};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::modules::Vars;
use crate::system::tidy;
use crate::windows::{text, wide};

/// The paths that open the devices of one kind.
fn paths(kind: &GUID, which: u32) -> Vec<String> {
    let mut len = 0u32;
    let sized = unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, kind, null(), which) };
    let mut list = vec![0u16; len as usize];
    if sized != CR_SUCCESS
        || unsafe { CM_Get_Device_Interface_ListW(kind, null(), list.as_mut_ptr(), len, which) }
            != CR_SUCCESS
    {
        return Vec::new();
    }
    list.split(|&u| u == 0)
        .filter(|path| !path.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The device a path opens, unless it has been unplugged.
fn device(path: &str) -> Option<u32> {
    let path = wide(path);
    let mut id = [0u16; 256];
    let (mut kind, mut size) = (0, size_of_val(&id) as u32);
    let found = unsafe {
        CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            id.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    let mut device = 0u32;
    (found == CR_SUCCESS
        && unsafe { CM_Locate_DevNodeW(&mut device, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
            == CR_SUCCESS)
        .then_some(device)
}

/// A property, as the units Windows stores it in.
fn property(device: u32, key: &DEVPROPKEY) -> Option<Vec<u16>> {
    let mut units = vec![0u16; 1024];
    let (mut kind, mut size) = (0, 2 * units.len() as u32);
    let found = unsafe {
        CM_Get_DevNode_PropertyW(
            device,
            key,
            &mut kind,
            units.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    units.truncate(size as usize / 2);
    (found == CR_SUCCESS).then_some(units)
}

/// What Device Manager calls it.
fn name(device: u32) -> Option<String> {
    [&DEVPKEY_Device_FriendlyName, &DEVPKEY_Device_DeviceDesc]
        .into_iter()
        .filter_map(|key| property(device, key))
        .map(|units| text(&units))
        .find(|name| !name.is_empty())
}

/// Each adapter. Switching Bluetooth off hides the radio, not the adapter.
pub fn bluetooth() -> Vec<Vars> {
    use windows_sys::Win32::Devices::Bluetooth::{
        BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS,
        GUID_BTHPORT_DEVICE_INTERFACE,
    };
    let adapters: Vec<(String, u32)> = paths(&GUID_BTHPORT_DEVICE_INTERFACE, EVER_SEEN)
        .into_iter()
        .filter_map(|path| device(&path).map(|d| (path, d)))
        .collect();
    if adapters.is_empty() {
        return Vec::new();
    }
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio = null_mut();
    let search = unsafe { BluetoothFindFirstRadio(&params, &mut radio) };
    let in_use = if search.is_null() {
        Vec::new()
    } else {
        unsafe {
            CloseHandle(radio);
            BluetoothFindRadioClose(search);
        }
        paths(&GUID_BTHPORT_DEVICE_INTERFACE, IN_USE)
    };
    adapters
        .into_iter()
        .map(|(path, device)| {
            let on = in_use.contains(&path);
            let mut v = vec![("state", if on { "On" } else { "Off" }.to_string())];
            v.extend(name(device).map(|n| ("name", n)));
            v
        })
        .collect()
}

/// Opens a device only to ask about it, which needs no rights.
fn open(path: &str) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().access_mode(0).open(path).ok()
}

/// A device's answer to a question.
fn ask<T: Copy + Default>(path: &str, question: u32) -> Option<T> {
    use std::os::windows::io::AsRawHandle;
    let device = open(path)?;
    let mut answer = T::default();
    let mut len = 0u32;
    let answered = unsafe {
        DeviceIoControl(
            device.as_raw_handle(),
            question,
            null(),
            0,
            (&raw mut answer).cast(),
            size_of::<T>() as u32,
            &mut len,
            null_mut(),
        )
    };
    // Some drivers say yes without filling it in.
    (answered != 0 && len as usize == size_of::<T>()).then_some(answer)
}

/// Each built-in screen. Others don't answer, or leave the answer blank.
pub fn brightness() -> Vec<Vars> {
    use windows_sys::Win32::Devices::Display::{
        GUID_DEVINTERFACE_MONITOR, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
    };
    paths(&GUID_DEVINTERFACE_MONITOR, IN_USE)
        .iter()
        .filter_map(|path| percent(&ask(path, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS)?))
        .map(|percent| {
            vec![
                ("name", "Built-in".into()),
                ("percent", percent.to_string()),
            ]
        })
        .collect()
}

/// The level in use: there is one for mains power and one for the battery.
fn percent(level: &DISPLAY_BRIGHTNESS) -> Option<u8> {
    match u32::from(level.ucDisplayPolicy) {
        0 => None,
        DISPLAYPOLICY_DC => Some(level.ucDCBrightness),
        _ => Some(level.ucACBrightness),
    }
}

/// Bytes every drive has read and written since Windows started it.
pub fn disk_bytes() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::Ioctl::{
        DISK_PERFORMANCE, GUID_DEVINTERFACE_DISK, IOCTL_DISK_PERFORMANCE,
    };
    paths(&GUID_DEVINTERFACE_DISK, IN_USE)
        .iter()
        .filter_map(|path| ask(path, IOCTL_DISK_PERFORMANCE))
        .map(|disk: DISK_PERFORMANCE| (disk.BytesRead as u64, disk.BytesWritten as u64))
        .reduce(|a, b| (a.0 + b.0, a.1 + b.1))
}

/// What one part of an input device is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Keyboard,
    Mouse,
    Touchpad,
    Gamepad,
}

/// Windows lists a device's keys, pointer and so on apart.
struct Part {
    /// The same for every part of one device.
    whole: (Vec<u16>, String),
    /// "VID_30FA&PID_1701&MI_01&COL01": sorts parts in the device's own order.
    id: String,
    is: Input,
    path: String,
    device: u32,
}

/// The container ID of everything built into the computer.
const COMPUTER: [u16; 8] = [0, 0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF];

fn parts() -> Vec<Part> {
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        GUID_DEVINTERFACE_HID, GUID_DEVINTERFACE_KEYBOARD, GUID_DEVINTERFACE_MOUSE,
    };
    let kinds = [
        (&GUID_DEVINTERFACE_KEYBOARD, Some(Input::Keyboard)),
        (&GUID_DEVINTERFACE_MOUSE, Some(Input::Mouse)),
        (&GUID_DEVINTERFACE_HID, None),
    ];
    let mut parts = Vec::new();
    for (kind, is) in kinds {
        for path in paths(kind, IN_USE) {
            let Some(device) = device(&path) else {
                continue;
            };
            let Some(is) = is.or_else(|| purpose(device)) else {
                continue;
            };
            let id = path.split('#').nth(1).unwrap_or_default().to_uppercase();
            let container = property(device, &DEVPKEY_Device_ContainerId);
            let whole = match container.filter(|c| *c != COMPUTER) {
                Some(container) => (container, String::new()),
                None => (Vec::new(), model(&id)),
            };
            parts.push(Part {
                whole,
                id,
                is,
                path,
                device,
            });
        }
    }
    parts.sort_by(|a, b| a.id.cmp(&b.id));
    parts
}

/// What a HID that Windows treats as neither keyboard nor mouse is for.
fn purpose(device: u32) -> Option<Input> {
    let ids = String::from_utf16_lossy(&property(device, &DEVPKEY_Device_HardwareIds)?);
    ids.split('\0').find_map(|id| match id {
        "HID_DEVICE_UP:000D_U:0005" => Some(Input::Touchpad),
        "HID_DEVICE_UP:0001_U:0004" | "HID_DEVICE_UP:0001_U:0005" => Some(Input::Gamepad),
        _ => None,
    })
}

/// The part of an ID that a device's parts share: "VID_30FA&PID_1701".
fn model(id: &str) -> String {
    let own = |word: &&str| !["MI_", "COL", "IG_"].iter().any(|p| word.starts_with(p));
    id.split('&').filter(own).collect::<Vec<_>>().join("&")
}

/// The part to name each device of one kind by. A device is what its first part
/// is, so a mouse's macro keys don't make it a keyboard. But a touchpad or a
/// gamepad always counts, and a receiver may stand for a keyboard and a mouse.
fn of_kind(parts: &[Part], kind: Input, receiver: impl Fn(&Part) -> bool) -> Vec<&Part> {
    let mut found = Vec::new();
    for (i, first) in parts.iter().enumerate() {
        if parts[..i].iter().any(|p| p.whole == first.whole) {
            continue;
        }
        let part = |is: Input| {
            let mut whole = parts[i..].iter().filter(|p| p.whole == first.whole);
            whole.find(|p| p.is == is)
        };
        found.extend(match kind {
            Input::Mouse if part(Input::Touchpad).is_some() => part(Input::Touchpad),
            Input::Gamepad => part(Input::Gamepad),
            _ => part(kind).filter(|_| first.is == kind || receiver(first)),
        });
    }
    found
}

/// Each device of one kind, however many parts it has.
pub fn inputs(kind: Input) -> Vec<Vars> {
    static PARTS: OnceLock<Vec<Part>> = OnceLock::new();
    let parts = PARTS.get_or_init(parts);
    let receiver = |part: &Part| own_name(part).is_some_and(|n| n.contains("Receiver"));
    lines(
        of_kind(parts, kind, receiver)
            .into_iter()
            .filter_map(own_name),
    )
}

/// What an input device is called: by its owner, by its maker or by Windows.
fn own_name(part: &Part) -> Option<String> {
    paired_name(part.device)
        .or_else(|| product(&part.path))
        .or_else(|| name(part.device))
}

/// The name of the paired Bluetooth device this is a part of.
fn paired_name(part: u32) -> Option<String> {
    let parent = |device: u32| {
        let mut parent = 0u32;
        (unsafe { CM_Get_Parent(&mut parent, device, 0) } == CR_SUCCESS).then_some(parent)
    };
    let paired = parent(parent(part)?)?;
    let id = text(&property(paired, &DEVPKEY_Device_InstanceId)?);
    id.to_uppercase()
        .starts_with(r"BTHLE\DEV_")
        .then(|| name(paired))?
}

/// The maker and product a HID gives itself.
fn product(path: &str) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_GetManufacturerString, HidD_GetProductString,
    };
    let device = open(path)?;
    let (mut maker, mut product) = ([0u16; 127], [0u16; 127]);
    let size = size_of_val(&product) as u32;
    let said = unsafe {
        HidD_GetManufacturerString(device.as_raw_handle(), maker.as_mut_ptr().cast(), size);
        HidD_GetProductString(device.as_raw_handle(), product.as_mut_ptr().cast(), size)
    };
    let product = text(&product);
    // The last is all that Windows' driver for built-in touchpads says.
    if !said || product.is_empty() || product == "HIDI2C Device" {
        return None;
    }
    Some(tidy(format!("{} {product}", text(&maker)).trim()))
}

pub fn cameras() -> Vec<Vars> {
    use windows_sys::Win32::Media::KernelStreaming::KSCATEGORY_VIDEO_CAMERA;
    let cameras = paths(&KSCATEGORY_VIDEO_CAMERA, IN_USE);
    lines(cameras.iter().filter_map(|path| name(device(path)?)))
}

/// A line for each different name.
fn lines(names: impl Iterator<Item = String>) -> Vec<Vars> {
    let mut lines: Vec<Vars> = Vec::new();
    for name in names {
        let line = vec![("name", name)];
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_brightness_is_none() {
        let level = |policy, mains, battery| {
            percent(&DISPLAY_BRIGHTNESS {
                ucDisplayPolicy: policy,
                ucACBrightness: mains,
                ucDCBrightness: battery,
            })
        };
        assert_eq!(level(1, 80, 40), Some(80));
        assert_eq!(level(2, 80, 40), Some(40));
        assert_eq!(level(2, 80, 0), Some(0));
        assert_eq!(level(0, 0, 0), None);
    }

    #[test]
    fn input_devices_are_what_they_were_bought_as() {
        use Input::{Gamepad, Keyboard, Mouse, Touchpad};
        let part = |whole: &str, id: &str, is| Part {
            whole: (Vec::new(), whole.into()),
            id: id.into(),
            is,
            path: String::new(),
            device: 0,
        };
        let parts = [
            part("touchpad", "FTCS1000", Mouse),
            part("touchpad", "FTCS1000&COL01", Mouse),
            part("touchpad", "FTCS1000&COL02", Touchpad),
            part("ps/2 keyboard", "MSFT0001", Keyboard),
            part("keyboard with a touchpad", "VID_045E&MI_00", Keyboard),
            part("keyboard with a touchpad", "VID_045E&MI_01", Mouse),
            part("keyboard with a touchpad", "VID_045E&MI_02", Touchpad),
            part("receiver", "VID_046D&MI_00", Keyboard),
            part("receiver", "VID_046D&MI_01&COL01", Mouse),
            part("gamepad with keys", "VID_054C&MI_00", Gamepad),
            part("gamepad with keys", "VID_054C&MI_01", Keyboard),
            part("mouse with macro keys", "VID_30FA&MI_00", Mouse),
            part("mouse with macro keys", "VID_30FA&MI_01&COL01", Keyboard),
        ];
        let ids = |kind| -> Vec<&str> {
            of_kind(&parts, kind, |p| p.whole.1 == "receiver")
                .iter()
                .map(|p| p.id.as_str())
                .collect()
        };
        assert_eq!(
            ids(Keyboard),
            ["MSFT0001", "VID_045E&MI_00", "VID_046D&MI_00"]
        );
        assert_eq!(
            ids(Mouse),
            [
                "FTCS1000&COL02",
                "VID_045E&MI_02",
                "VID_046D&MI_01&COL01",
                "VID_30FA&MI_00"
            ]
        );
        assert_eq!(ids(Gamepad), ["VID_054C&MI_00"]);
    }

    #[test]
    fn parts_of_a_built_in_device_share_a_model() {
        assert_eq!(model("FTCS1000"), "FTCS1000");
        assert_eq!(model("FTCS1000&COL02"), "FTCS1000");
        assert_eq!(model("VID_30FA&PID_1701&MI_01&COL01"), "VID_30FA&PID_1701");
    }
}
