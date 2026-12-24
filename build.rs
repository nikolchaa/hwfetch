// Windows loads every imported DLL before `main`. Most of these are only
// needed by one section, or only at full detail, so they load on first call.
const DELAYED: &[&str] = &[
    "advapi32.dll",
    "api-ms-win-shcore-scaling-l1-1-1.dll",
    "bluetoothapis.dll",
    "cfgmgr32.dll",
    "combase.dll",
    "d3d11.dll",
    "dxgi.dll",
    "gdi32.dll",
    "hid.dll",
    "iphlpapi.dll",
    "netapi32.dll",
    "ole32.dll",
    "oleaut32.dll",
    "pdh.dll",
    "powrprof.dll",
    "propsys.dll",
    "psapi.dll",
    "secur32.dll",
    "setupapi.dll",
    "shell32.dll",
    "tbs.dll",
    "user32.dll",
    "version.dll",
    "wlanapi.dll",
    "ws2_32.dll",
    "wtsapi32.dll",
];

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dll in DELAYED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        // A DLL nothing imports is fine to name.
        println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
    }
}
