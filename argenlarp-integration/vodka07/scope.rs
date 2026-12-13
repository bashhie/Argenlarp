//! Native Windows pipeline-cache scope: adapter instance, driver and PIX mode.
//! Missing identity stays memory-only; never use a model-name fallback.
use std::sync::{Mutex, OnceLock};
use windows::{
    core::Interface,
    Win32::{
        Devices::Display::{
            DisplayConfigGetDeviceInfo, DISPLAYCONFIG_ADAPTER_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
        },
        Graphics::Dxgi::{
            IDXGIAdapter1, IDXGIAdapter3, IDXGIDevice, DXGI_ADAPTER_DESC1,
            DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE,
        },
    },
};

static NAME: OnceLock<Option<String>> = OnceLock::new();
static MEMORY: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
static TEST_IDENTITY: AtomicBool = AtomicBool::new(false);

fn name_for(desc: &DXGI_ADAPTER_DESC1, instance: &[u16], driver: u64, pix: bool) -> Option<String> {
    if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32 != 0
        || desc.VendorId == 0
        || desc.DeviceId == 0
        || driver == 0
    {
        return None;
    }
    // A display path, not the model name or per-boot LUID, distinguishes
    // identical adapters. Without it this process must not use a disk scope.
    let end = instance.iter().position(|unit| *unit == 0).filter(|end| *end > 0)?;
    let mut hash = blake3::Hasher::new();
    for id in [desc.VendorId, desc.DeviceId, desc.SubSysId, desc.Revision] {
        hash.update(&id.to_le_bytes());
    }
    for unit in &instance[..end] {
        let unit = u8::try_from(*unit).map_or(*unit, |ascii| u16::from(ascii.to_ascii_lowercase()));
        hash.update(&unit.to_le_bytes());
    }
    Some(format!("blobs-windows-v1-{}-{driver:016x}-{}", hash.finalize(), if pix { "pix" } else { "plain" }))
}

pub fn name() -> Option<&'static str> {
    #[cfg(test)]
    if TEST_IDENTITY.load(Ordering::Acquire) {
        return Some("blobs-windows-test-fixture");
    }
    NAME.get().and_then(|scope| scope.as_deref())
}

pub fn initialize(adapter: &IDXGIAdapter1) {
    let scope = adapter.cast::<IDXGIAdapter3>().ok().and_then(|adapter| unsafe {
        let desc = adapter.GetDesc1().ok()?;
        let mut name = DISPLAYCONFIG_ADAPTER_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
                size: std::mem::size_of::<DISPLAYCONFIG_ADAPTER_NAME>() as u32,
                adapterId: desc.AdapterLuid,
                id: 0,
            },
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo((&raw mut name).cast()) != 0 {
            return None;
        }
        let driver = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok()? as u64;
        name_for(&desc, name.adapterDevicePath.as_slice(), driver, crate::pix::capturing())
    });
    let _ = NAME.set(scope);
}

// Missing native identity retains bounded per-process data only; disk stays untouched.
pub fn memory_get(key: &str) -> Option<Vec<u8>> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|r| r.0 == key).map(|r| r.1.clone())
}

pub fn memory_put(key: &str, bytes: &[u8]) {
    let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    let used: usize = memory.iter().map(|r| r.1.len()).sum();
    if bytes.len() <= 16 * 1024 * 1024
        && used + bytes.len() <= 64 * 1024 * 1024
        && !memory.iter().any(|r| r.0 == key)
    {
        memory.push((key.into(), bytes.into()));
    }
}

#[cfg(test)]
pub fn test_identity() {
    TEST_IDENTITY.store(true, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc() -> DXGI_ADAPTER_DESC1 {
        DXGI_ADAPTER_DESC1 { VendorId: 0x10de, DeviceId: 0x2d04, SubSysId: 3, Revision: 1, ..Default::default() }
    }

    #[test]
    fn native_disk_scope_preserves_adapter_driver_and_pix_identity() {
        let d = desc();
        let base = name_for(&d, &[65, 0], 7, false).unwrap();
        assert_eq!(base, name_for(&d, &[65, 0], 7, false).unwrap());
        assert_ne!(base, name_for(&d, &[66, 0], 7, false).unwrap());
        assert_ne!(base, name_for(&d, &[65, 0], 8, false).unwrap());
        assert_ne!(base, name_for(&d, &[65, 0], 7, true).unwrap());
        assert_eq!(base, name_for(&d, &[97, 0], 7, false).unwrap());
        assert!(name_for(&d, &[0], 7, false).is_none());
        assert!(name_for(&d, &[65], 7, false).is_none());
        assert!(name_for(&d, &[65, 0], 0, false).is_none());
        assert!(base.starts_with("blobs-windows-v1-"));
    }

    #[test]
    fn legacy_windows_blobs_are_ignored_and_incomplete_identity_reuses_only_memory() {
        let scratch = std::env::temp_dir().join(format!("argenlarp-native-scope-{}", std::process::id()));
        std::fs::create_dir_all(scratch.join("blobs")).unwrap();
        std::fs::write(scratch.join("blobs/legacy"), b"legacy").unwrap();
        assert!(name_for(&desc(), &[0], 7, false).is_none());
        let scope = name_for(&desc(), &[65, 0], 7, false).unwrap();
        assert!(!scratch.join(scope).join("legacy").exists());
        memory_put("scope-test", b"same-process");
        assert_eq!(memory_get("scope-test").unwrap(), b"same-process");
        assert_eq!(std::fs::read(scratch.join("blobs/legacy")).unwrap(), b"legacy");
        let _ = std::fs::remove_dir_all(scratch);
    }
}
