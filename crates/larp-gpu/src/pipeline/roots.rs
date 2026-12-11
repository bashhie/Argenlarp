//! Coalesce description serialization as well as native creation. Adapted from the
//! project's local optimization snapshot; the serialized-byte cache in `host`
//! remains authoritative, including its per-device lifetime and retry behavior.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{HRESULT, Interface};

type Root = (ID3D12RootSignature, Arc<[u8]>);
type Cell = Arc<OnceLock<Result<Root, HRESULT>>>;
type Roots = HashMap<(usize, [u8; 32]), Cell>;
static ROOTS: LazyLock<Mutex<Roots>> = LazyLock::new(Default::default);
static SERIALIZED: AtomicU64 = AtomicU64::new(0);
static REUSED: AtomicU64 = AtomicU64::new(0);

pub(super) fn flags(compute: bool) -> D3D12_ROOT_SIGNATURE_FLAGS {
    (if compute {
        D3D12_ROOT_SIGNATURE_FLAG_NONE
    } else {
        D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT
    }) | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED
        | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED
}

/// Hash active fields only. The caller's live arrays and boxed descriptor ranges
/// are those supplied synchronously to D3D12; neither padding nor pointers are keys.
fn key(
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    let mut word = |v: u32| {
        h.update(&v.to_le_bytes());
    };
    word(D3D_ROOT_SIGNATURE_VERSION_1_1.0 as u32);
    word(flags(compute).0 as u32);
    word(params.len() as u32);
    for p in params {
        word(p.ParameterType.0 as u32);
        word(p.ShaderVisibility.0 as u32);
        // SAFETY: HostPipeline builds each union member according to ParameterType,
        // and keeps every range box alive through this call and serialization.
        unsafe {
            match p.ParameterType {
                D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS => {
                    let c = p.Anonymous.Constants;
                    for v in [c.ShaderRegister, c.RegisterSpace, c.Num32BitValues] {
                        word(v);
                    }
                }
                D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE => {
                    let t = p.Anonymous.DescriptorTable;
                    word(t.NumDescriptorRanges);
                    if t.NumDescriptorRanges != 0 {
                        for r in std::slice::from_raw_parts(
                            t.pDescriptorRanges,
                            t.NumDescriptorRanges as usize,
                        ) {
                            for v in [
                                r.RangeType.0 as u32,
                                r.NumDescriptors,
                                r.BaseShaderRegister,
                                r.RegisterSpace,
                                r.Flags.0 as u32,
                                r.OffsetInDescriptorsFromTableStart,
                            ] {
                                word(v);
                            }
                        }
                    }
                }
                D3D12_ROOT_PARAMETER_TYPE_CBV
                | D3D12_ROOT_PARAMETER_TYPE_SRV
                | D3D12_ROOT_PARAMETER_TYPE_UAV => {
                    let d = p.Anonymous.Descriptor;
                    for v in [d.ShaderRegister, d.RegisterSpace, d.Flags.0 as u32] {
                        word(v);
                    }
                }
                _ => unreachable!("root parameter not constructed by HostPipeline"),
            }
        }
    }
    word(samplers.len() as u32);
    for s in samplers {
        for v in [
            s.Filter.0 as u32,
            s.AddressU.0 as u32,
            s.AddressV.0 as u32,
            s.AddressW.0 as u32,
            s.MipLODBias.to_bits(),
            s.MaxAnisotropy,
            s.ComparisonFunc.0 as u32,
            s.BorderColor.0 as u32,
            s.MinLOD.to_bits(),
            s.MaxLOD.to_bits(),
            s.ShaderRegister,
            s.RegisterSpace,
            s.ShaderVisibility.0 as u32,
        ] {
            word(v);
        }
    }
    *h.finalize().as_bytes()
}

pub(super) fn get(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> windows::core::Result<Root> {
    let key = (device.as_raw() as usize, key(params, samplers, compute));
    let cell = {
        let mut roots = ROOTS.lock().unwrap_or_else(|e| e.into_inner());
        roots.entry(key).or_default().clone()
    };
    let mut made_here = false;
    let result = cell.get_or_init(|| {
        made_here = true;
        SERIALIZED.fetch_add(1, Relaxed);
        super::host::serialize_root(device, params, samplers, compute)
            .map(|(root, bytes)| (root, Arc::from(bytes)))
            .map_err(|e| e.code())
    });
    if !made_here {
        REUSED.fetch_add(1, Relaxed);
    }
    // Match upstream: a transient failure must be retried. Remove only this
    // failed generation, so a departing waiter cannot remove a newer one.
    if result.is_err() {
        let mut roots = ROOTS.lock().unwrap_or_else(|e| e.into_inner());
        if roots.get(&key).is_some_and(|kept| Arc::ptr_eq(kept, &cell)) {
            roots.remove(&key);
        }
    }
    result.clone().map_err(windows::core::Error::from)
}

pub(crate) fn counts() -> [u64; 2] {
    [SERIALIZED.load(Relaxed), REUSED.load(Relaxed)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constants(n: u32) -> D3D12_ROOT_PARAMETER1 {
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: n,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        }
    }

    fn table(ranges: &[D3D12_DESCRIPTOR_RANGE1]) -> D3D12_ROOT_PARAMETER1 {
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                    NumDescriptorRanges: ranges.len() as u32,
                    pDescriptorRanges: ranges.as_ptr(),
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        }
    }

    #[test]
    fn content_keys_include_each_range_field_and_ignore_addresses() {
        let range = D3D12_DESCRIPTOR_RANGE1 {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 2,
            BaseShaderRegister: 3,
            RegisterSpace: 2,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let copy = Box::new([range]);
        let original = key(&[table(&[range])], &[], true);
        assert_eq!(original, key(&[table(&copy[..])], &[], true));
        for changed in [
            D3D12_DESCRIPTOR_RANGE1 {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                ..range
            },
            D3D12_DESCRIPTOR_RANGE1 {
                NumDescriptors: 3,
                ..range
            },
            D3D12_DESCRIPTOR_RANGE1 {
                BaseShaderRegister: 4,
                ..range
            },
            D3D12_DESCRIPTOR_RANGE1 {
                RegisterSpace: 3,
                ..range
            },
            D3D12_DESCRIPTOR_RANGE1 {
                Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
                ..range
            },
            D3D12_DESCRIPTOR_RANGE1 {
                OffsetInDescriptorsFromTableStart: 0,
                ..range
            },
        ] {
            assert_ne!(original, key(&[table(&[changed])], &[], true));
        }
        assert_ne!(original, key(&[table(&[range, range])], &[], true));
        assert_ne!(original, key(&[table(&[])], &[], true));
    }

    #[test]
    fn content_keys_include_constants_descriptors_visibility_and_flags() {
        let p = constants(4);
        let original = key(&[p], &[], true);
        assert_ne!(original, key(&[constants(8)], &[], true));
        assert_ne!(original, key(&[p], &[], false));
        assert_ne!(
            original,
            key(
                &[D3D12_ROOT_PARAMETER1 {
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                    ..p
                }],
                &[],
                true
            )
        );
        assert_ne!(original, key(&[], &[], true));
        assert_ne!(original, key(&[p, p], &[], true));
        for (register, space, values) in [(1, 0, 4), (0, 1, 4), (0, 0, 5)] {
            let changed = D3D12_ROOT_PARAMETER1 {
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: register,
                        RegisterSpace: space,
                        Num32BitValues: values,
                    },
                },
                ..p
            };
            assert_ne!(original, key(&[changed], &[], true));
        }
        let descriptor = |kind, register, space, flags| D3D12_ROOT_PARAMETER1 {
            ParameterType: kind,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: register,
                    RegisterSpace: space,
                    Flags: flags,
                },
            },
        };
        let base = key(
            &[descriptor(
                D3D12_ROOT_PARAMETER_TYPE_CBV,
                0,
                0,
                D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
            )],
            &[],
            true,
        );
        for changed in [
            descriptor(
                D3D12_ROOT_PARAMETER_TYPE_SRV,
                0,
                0,
                D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
            ),
            descriptor(
                D3D12_ROOT_PARAMETER_TYPE_UAV,
                0,
                0,
                D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
            ),
            descriptor(
                D3D12_ROOT_PARAMETER_TYPE_CBV,
                1,
                0,
                D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
            ),
            descriptor(
                D3D12_ROOT_PARAMETER_TYPE_CBV,
                0,
                1,
                D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
            ),
            descriptor(
                D3D12_ROOT_PARAMETER_TYPE_CBV,
                0,
                0,
                D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
            ),
        ] {
            assert_ne!(base, key(&[changed], &[], true));
        }
    }

    #[test]
    fn content_keys_include_all_sampler_fields_and_float_bits() {
        let s = D3D12_STATIC_SAMPLER_DESC::default();
        let original = key(&[], &[s], false);
        for changed in [
            D3D12_STATIC_SAMPLER_DESC {
                Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                MipLODBias: -0.0,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                MaxAnisotropy: 1,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                BorderColor: D3D12_STATIC_BORDER_COLOR_OPAQUE_WHITE,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC { MinLOD: 1.0, ..s },
            D3D12_STATIC_SAMPLER_DESC { MaxLOD: 1.0, ..s },
            D3D12_STATIC_SAMPLER_DESC {
                ShaderRegister: 1,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                RegisterSpace: 1,
                ..s
            },
            D3D12_STATIC_SAMPLER_DESC {
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                ..s
            },
        ] {
            assert_ne!(original, key(&[], &[changed], false));
        }
    }

    #[test]
    fn concurrent_pipeline_permutations_share_one_native_root_signature() {
        // Other unit tests may initialize the process's system runtime before
        // this test runs. ApplyToGlobalState must precede every device creation,
        // so run the hardware assertions in their own test process.
        const CHILD: &str = "ROOT_SIGNATURE_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["pipeline::roots::tests::concurrent_pipeline_permutations_share_one_native_root_signature", "--exact", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            eprintln!(
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(result.status.success(), "isolated D3D12 assertions failed");
            return;
        }
        // A library test has none of the application's Agility exports. Select
        // its runtime for the serializer too, preserving the production flags.
        let device = unsafe {
            let sdk = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("D3D12");
            let factory: Option<ID3D12DeviceFactory> = if sdk.join("D3D12Core.dll").is_file() {
                let sdk = std::ffi::CString::new(sdk.to_str().unwrap()).unwrap();
                let mut configuration: Option<ID3D12SDKConfiguration1> = None;
                D3D12GetInterface(&CLSID_D3D12SDKConfiguration, &mut configuration).unwrap();
                let factory: ID3D12DeviceFactory = configuration
                    .unwrap()
                    .CreateDeviceFactory(620, windows::core::PCSTR(sdk.as_ptr().cast()))
                    .expect("the test's Agility SDK must match the application's SDK 620");
                factory.ApplyToGlobalState().unwrap();
                let debug: ID3D12Debug = factory
                    .GetConfigurationInterface(&CLSID_D3D12Debug)
                    .unwrap();
                debug.EnableDebugLayer();
                Some(factory)
            } else {
                let mut debug: Option<ID3D12Debug> = None;
                D3D12GetDebugInterface(&mut debug).unwrap();
                debug.unwrap().EnableDebugLayer();
                None
            };
            let mut device: Option<ID3D12Device> = None;
            let level = windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
            match &factory {
                Some(factory) => factory.CreateDevice(None, level, &mut device),
                None => D3D12CreateDevice(None, level, &mut device),
            }
            .unwrap();
            let device = device.unwrap();
            let mut model = D3D12_FEATURE_DATA_SHADER_MODEL {
                HighestShaderModel: D3D_SHADER_MODEL_6_6,
            };
            device
                .CheckFeatureSupport(
                    D3D12_FEATURE_SHADER_MODEL,
                    (&raw mut model).cast(),
                    size_of_val(&model) as u32,
                )
                .unwrap();
            assert!(
                model.HighestShaderModel.0 >= D3D_SHADER_MODEL_6_6.0,
                "SM 6.6 is required; on Windows 10 place the application's Agility SDK 620 and debug layer in D3D12 beside this test executable"
            );
            device
        };
        let barrier = std::sync::Barrier::new(8);
        let before = counts()[0];
        let results = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..8)
                .map(|_| {
                    let (device, barrier) = (&device, &barrier);
                    scope.spawn(move || {
                        let params = [constants(4)];
                        barrier.wait();
                        get(device, &params, &[], true).unwrap()
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(
            counts()[0] - before,
            1,
            "exactly one serialization and native initialization"
        );
        assert!(
            results
                .iter()
                .all(|r| r.0.as_raw() == results[0].0.as_raw())
        );
        assert!(results.iter().all(|r| Arc::ptr_eq(&r.1, &results[0].1)));
        assert_ne!(
            get(&device, &[constants(8)], &[], true).unwrap().0.as_raw(),
            results[0].0.as_raw()
        );
        let params = [constants(12)];
        let expected = super::super::host::serialize_root(&device, &params, &[], true).unwrap();
        let shared = get(&device, &params, &[], true).unwrap();
        assert_eq!(
            expected.0.as_raw(),
            shared.0.as_raw(),
            "upstream byte cache remains authoritative"
        );
        assert_eq!(
            expected.1.as_slice(),
            &*shared.1,
            "blob keys retain identical serialized bytes"
        );
        let began = std::time::Instant::now();
        for _ in 0..2000 {
            std::hint::black_box(
                super::super::host::serialize_root(&device, &params, &[], true).unwrap(),
            );
        }
        let upstream_us = began.elapsed().as_micros();
        let began = std::time::Instant::now();
        for _ in 0..2000 {
            std::hint::black_box(get(&device, &params, &[], true).unwrap());
        }
        eprintln!(
            "2,000 repeated descriptions: upstream serialize+byte-cache {upstream_us} us; content cache {} us",
            began.elapsed().as_micros()
        );
        let info = device.cast::<ID3D12InfoQueue>().unwrap();
        // SAFETY: aligned buffers sized by the runtime, alive through each read.
        unsafe {
            for i in 0..info.GetNumStoredMessages() {
                let mut size = 0;
                info.GetMessage(i, None, &mut size).unwrap();
                let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
                let message = storage.as_mut_ptr().cast::<D3D12_MESSAGE>();
                info.GetMessage(i, Some(message), &mut size).unwrap();
                let message = &*message;
                let text = std::slice::from_raw_parts(
                    message.pDescription.cast::<u8>(),
                    message.DescriptionByteLength,
                );
                eprintln!(
                    "D3D12 message {}: {}",
                    message.ID.0,
                    String::from_utf8_lossy(text).trim_end_matches('\0')
                );
                assert!(
                    message.Severity != D3D12_MESSAGE_SEVERITY_ERROR
                        && message.Severity != D3D12_MESSAGE_SEVERITY_CORRUPTION
                );
            }
            info.ClearStoredMessages();
        }
        // The deliberately invalid 65-DWORD description must fail on every
        // retry. Its expected debug errors are separate from the valid checks.
        let before = counts()[0];
        for _ in 0..2 {
            assert_eq!(
                get(&device, &[constants(65)], &[], true)
                    .unwrap_err()
                    .code(),
                windows::Win32::Foundation::E_INVALIDARG
            );
        }
        assert_eq!(counts()[0] - before, 2);
    }
}
