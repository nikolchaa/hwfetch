//! Devices as Windows knows them, from its Plug and Play manager.

use std::mem::{size_of, size_of_val};
use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_PropertyW, CM_Locate_DevNodeW,
    CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES as EVER_SEEN,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT as IN_USE, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPKEY_Device_InstanceId,
};
use windows_sys::Win32::Foundation::{CloseHandle, DEVPROPKEY};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::modules::Vars;
use crate::windows::wide;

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

fn property(device: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut text = [0u16; 256];
    let (mut kind, mut size) = (0, size_of_val(&text) as u32);
    let found = unsafe {
        CM_Get_DevNode_PropertyW(
            device,
            key,
            &mut kind,
            text.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    let end = text.iter().position(|&u| u == 0)?;
    let text = String::from_utf16_lossy(&text[..end]).trim().to_string();
    (found == CR_SUCCESS && !text.is_empty()).then_some(text)
}

/// What Device Manager calls it.
fn name(device: u32) -> Option<String> {
    property(device, &DEVPKEY_Device_FriendlyName)
        .or_else(|| property(device, &DEVPKEY_Device_DeviceDesc))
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

/// A device's answer to a question that needs no rights to ask.
fn ask<T: Copy + Default>(path: &str, question: u32) -> Option<T> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    let device = std::fs::OpenOptions::new().access_mode(0).open(path).ok()?;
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
    (answered != 0).then_some(answer)
}

/// Each built-in screen. Only those answer.
pub fn brightness() -> Vec<Vars> {
    use windows_sys::Win32::Devices::Display::{
        DISPLAYPOLICY_DC, DISPLAY_BRIGHTNESS, GUID_DEVINTERFACE_MONITOR,
        IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
    };
    paths(&GUID_DEVINTERFACE_MONITOR, IN_USE)
        .iter()
        .filter_map(|path| ask(path, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS))
        .map(|level: DISPLAY_BRIGHTNESS| {
            let percent = match u32::from(level.ucDisplayPolicy) {
                DISPLAYPOLICY_DC => level.ucDCBrightness,
                _ => level.ucACBrightness,
            };
            vec![
                ("name", "Built-in".into()),
                ("percent", percent.to_string()),
            ]
        })
        .collect()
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
