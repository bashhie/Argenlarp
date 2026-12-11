//! DXGI discovery adapted from VODKA, GPL-3.0-or-later. Modified 2026-12-09:
//! enumerate physical adapters, CPU brand and installed RAM; no live sampling.
use serde::Serialize;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub name: String,
    pub dedicated_bytes: u64,
    pub shared_bytes: u64,
    pub vendor_id: u32,
    pub driver: Option<String>,
    pub d3d12: bool,
    pub shader_model: Option<String>,
    pub binding_tier: Option<i32>,
    pub raytracing_tier: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub adapters: Vec<Adapter>,
    pub logical_cores: usize,
    pub os: String,
    pub cpu: String,
    pub memory_bytes: Option<u64>,
}

#[cfg(windows)]
pub fn file_version(path: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::Storage::FileSystem::*,
        core::{PCWSTR, w},
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a bounded, aligned buffer owns all version-resource bytes. The
    // returned fixed-info pointer is read only while that buffer is alive.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 || size > 1024 * 1024 {
            return None;
        }
        let mut bytes = vec![0u32; (size as usize).div_ceil(4)];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, bytes.as_mut_ptr().cast()).ok()?;
        let (mut value, mut length) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(bytes.as_ptr().cast(), w!("\\"), &mut value, &mut length).as_bool()
            || value.is_null()
            || length < std::mem::size_of::<VS_FIXEDFILEINFO>() as u32
        {
            return None;
        }
        let info = &*value.cast::<VS_FIXEDFILEINFO>();
        if info.dwSignature != 0xfeef04bd {
            return None;
        }
        Some(format!(
            "{}.{}.{}.{}",
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xffff,
            info.dwFileVersionLS >> 16,
            info.dwFileVersionLS & 0xffff
        ))
    }
}
#[cfg(not(windows))]
pub fn file_version(_: &std::path::Path) -> Option<String> {
    None
}

#[cfg(windows)]
pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::{
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
                IDXGIFactory6,
            },
            System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW},
        },
        core::Interface,
    };
    let mut adapters = Vec::new();
    // SAFETY: COM objects own their references; all descriptors are API-filled values.
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let preferred = factory.cast::<IDXGIFactory6>().ok();
            for index in 0..32 {
                let adapter = preferred.as_ref().map_or_else(
                    || factory.EnumAdapters1(index),
                    |f| {
                        f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                            index,
                            DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                        )
                    },
                );
                let Ok(adapter) = adapter else { break };
                if let Ok(desc) = adapter.GetDesc1()
                    && desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0
                {
                    let (d3d12, shader_model, binding_tier, raytracing_tier) =
                        capabilities(&adapter);
                    let driver = adapter
                        .CheckInterfaceSupport(&IDXGIDevice::IID)
                        .ok()
                        .map(|v| {
                            let v = v as u64;
                            format!(
                                "{}.{}.{}.{}",
                                v >> 48,
                                (v >> 32) & 0xffff,
                                (v >> 16) & 0xffff,
                                v & 0xffff
                            )
                        });
                    adapters.push(Adapter {
                        name: String::from_utf16_lossy(&desc.Description)
                            .trim_end_matches('\0')
                            .into(),
                        dedicated_bytes: desc.DedicatedVideoMemory as u64,
                        shared_bytes: desc.SharedSystemMemory as u64,
                        vendor_id: desc.VendorId,
                        driver,
                        d3d12,
                        shader_model,
                        binding_tier,
                        raytracing_tier,
                    });
                }
            }
        }
    }
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: version and memory structures have their required size fields initialized.
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        format!(
            "Windows {} · {}.{}.{}",
            if version.dwBuildNumber >= 22000 {
                "11"
            } else {
                "10"
            },
            version.dwMajorVersion,
            version.dwMinorVersion,
            version.dwBuildNumber
        )
    } else {
        "Windows (version unavailable)".into()
    };
    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let memory_bytes = unsafe { GlobalMemoryStatusEx(&mut memory) }
        .ok()
        .map(|()| memory.ullTotalPhys);
    let mut cpu = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unavailable".into());
    #[cfg(target_arch = "x86_64")]
    // Extended leaves are queried only after the CPU advertises them.
    {
        use std::arch::x86_64::__cpuid;
        if __cpuid(0x80000000).eax >= 0x80000004 {
            let mut bytes = Vec::new();
            for leaf in 0x80000002..=0x80000004 {
                let r = __cpuid(leaf);
                for word in [r.eax, r.ebx, r.ecx, r.edx] {
                    bytes.extend_from_slice(&word.to_le_bytes());
                }
            }
            cpu = String::from_utf8_lossy(&bytes)
                .trim_matches('\0')
                .trim()
                .into();
        }
    }
    Hardware {
        adapters,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        cpu,
        memory_bytes,
    }
}

#[cfg(windows)]
fn capabilities(
    adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter1,
) -> (bool, Option<String>, Option<i32>, Option<String>) {
    use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_12_0, Direct3D12::*};
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: the probe creates a temporary device on this enumerated adapter;
    // CheckFeatureSupport receives correctly sized, initialized structures.
    unsafe {
        if D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_12_0, &mut device).is_err() {
            return (false, None, None, None);
        }
        let Some(device) = device else {
            return (false, None, None, None);
        };
        let mut model = None;
        for sm in [
            0x69, 0x68, 0x67, 0x66, 0x65, 0x64, 0x63, 0x62, 0x61, 0x60, 0x51,
        ] {
            let mut feature = D3D12_FEATURE_DATA_SHADER_MODEL {
                HighestShaderModel: D3D_SHADER_MODEL(sm),
            };
            if device
                .CheckFeatureSupport(
                    D3D12_FEATURE_SHADER_MODEL,
                    (&mut feature as *mut D3D12_FEATURE_DATA_SHADER_MODEL).cast(),
                    std::mem::size_of_val(&feature) as u32,
                )
                .is_ok()
            {
                let value = feature.HighestShaderModel.0;
                model = Some(format!("{}.{}", value >> 4, value & 15));
                break;
            }
        }
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        let binding = device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS,
                (&mut options as *mut D3D12_FEATURE_DATA_D3D12_OPTIONS).cast(),
                std::mem::size_of_val(&options) as u32,
            )
            .ok()
            .map(|()| options.ResourceBindingTier.0);
        let mut options5 = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let raytracing = device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                (&mut options5 as *mut D3D12_FEATURE_DATA_D3D12_OPTIONS5).cast(),
                std::mem::size_of_val(&options5) as u32,
            )
            .ok()
            .map(|()| {
                match options5.RaytracingTier {
                    D3D12_RAYTRACING_TIER_1_1 => "1.1",
                    D3D12_RAYTRACING_TIER_1_0 => "1.0",
                    _ => "Unsupported",
                }
                .to_owned()
            });
        (true, model, binding, raytracing)
    }
}
#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        adapters: Vec::new(),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.into(),
        cpu: std::env::consts::ARCH.into(),
        memory_bytes: None,
    }
}
