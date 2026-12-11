use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, PCSTR, s};

use super::*;

fn buffer(
    device: &ID3D12Device,
    heap: D3D12_HEAP_TYPE,
    bytes: u64,
    state: D3D12_RESOURCE_STATES,
) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: if heap == D3D12_HEAP_TYPE_DEFAULT {
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        } else {
            D3D12_RESOURCE_FLAG_NONE
        },
        ..Default::default()
    };
    let properties = D3D12_HEAP_PROPERTIES {
        Type: heap,
        ..Default::default()
    };
    let mut resource = None;
    // SAFETY: valid buffer description and output pointer, owned by the test.
    unsafe {
        device.CreateCommittedResource(
            &properties,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            state,
            None,
            &mut resource,
        )
    }
    .unwrap();
    resource.unwrap()
}

fn upload(device: &ID3D12Device, words: &[u32]) -> ID3D12Resource {
    let resource = buffer(
        device,
        D3D12_HEAP_TYPE_UPLOAD,
        std::mem::size_of_val(words) as u64,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    );
    // SAFETY: the upload allocation holds exactly these words and is not in use.
    unsafe {
        let mut ptr = std::ptr::null_mut();
        resource
            .Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut ptr))
            .unwrap();
        std::ptr::copy_nonoverlapping(words.as_ptr(), ptr.cast(), words.len());
        resource.Unmap(0, None);
    }
    resource
}

fn read(resource: &ID3D12Resource, words: usize) -> Vec<u32> {
    // SAFETY: the caller has waited for the GPU copy to finish.
    unsafe {
        let mut ptr = std::ptr::null_mut();
        resource
            .Map(
                0,
                Some(&D3D12_RANGE {
                    Begin: 0,
                    End: words * 4,
                }),
                Some(&mut ptr),
            )
            .unwrap();
        let result = std::slice::from_raw_parts(ptr.cast::<u32>(), words).to_vec();
        resource.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        result
    }
}

fn submit(device: &ID3D12Device, list: &ID3D12GraphicsCommandList) {
    // SAFETY: all referenced resources and the allocator stay alive until this returns.
    unsafe {
        list.Close().unwrap();
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        queue.Signal(&fence, 1).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        let waited = WaitForSingleObject(event, 30_000);
        CloseHandle(event).unwrap();
        assert_eq!(waited, WAIT_OBJECT_0, "indirect test fence");
        device.GetDeviceRemovedReason().unwrap();
    }
}

/// Runs both argument layouts through real ExecuteIndirect, then verifies their
/// output and root state. DEFAULT/UPLOAD/READBACK heaps work on discrete GPUs;
/// this test does not depend on CPU-writeback UAV heaps or unified memory.
#[test]
#[ignore = "requires a native D3D12 hardware adapter; run alone for debug-layer validation"]
fn gpu_generated_split_dispatch_matches_fallback_and_resets_only_its_root_word() {
    // If supplied, use the same SDK as the application. Without it this also
    // exercises the conservative system D3D12 path.
    let sdk = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("D3D12");
    if sdk.join("D3D12Core.dll").is_file() {
        let path = std::ffi::CString::new(sdk.to_str().unwrap()).unwrap();
        // SAFETY: this ignored test runs alone, before any device creation.
        unsafe {
            let mut config: Option<ID3D12SDKConfiguration1> = None;
            D3D12GetInterface(&CLSID_D3D12SDKConfiguration, &mut config).unwrap();
            let factory: ID3D12DeviceFactory = config
                .unwrap()
                .CreateDeviceFactory(620, PCSTR(path.as_ptr().cast()))
                .unwrap();
            factory.ApplyToGlobalState().unwrap();
        }
        eprintln!("runtime: application Agility 620");
    } else {
        eprintln!("runtime: system D3D12");
    }
    // SAFETY: debug layer activation precedes creation of this test's device.
    let messages = unsafe {
        let mut debug: Option<ID3D12Debug> = None;
        if D3D12GetDebugInterface(&mut debug).is_ok() {
            debug.unwrap().EnableDebugLayer();
        }
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByLuid(device.GetAdapterLuid()).unwrap();
        let desc = adapter.GetDesc1().unwrap();
        assert_eq!(desc.Flags & 2, 0, "hardware adapter required");
        eprintln!(
            "adapter: {}",
            String::from_utf16_lossy(&desc.Description).trim_end_matches('\0')
        );
        let mut caps = D3D12_FEATURE_DATA_D3D12_OPTIONS21::default();
        let queried = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS21,
            (&raw mut caps).cast(),
            size_of_val(&caps) as u32,
        );
        eprintln!(
            "Work Graphs query: {queried:?}, tier: {:?}, device9: {}",
            caps.WorkGraphsTier,
            device.cast::<ID3D12Device9>().is_ok()
        );
        let mut barriers = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
        let queried = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS12,
            (&raw mut barriers).cast(),
            size_of_val(&barriers) as u32,
        );
        eprintln!(
            "enhanced barriers: {queried:?}, supported: {:?}; mesh SM6.6: {:?}",
            barriers.EnhancedBarriersSupported,
            crate::host::mesh_shaders_supported(&device)
        );
        let messages = device.cast::<ID3D12InfoQueue>().ok();
        (device, messages)
    };
    let (device, messages) = messages;
    let clamp = make_for(&device).unwrap();
    let root = crate::host::root_signature_from_params(
        &device,
        &[
            crate::host::root_param_constants(0, 3),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ],
    )
    .unwrap();
    let source = "
cbuffer Base : register(b0) { uint left; uint base; uint right; };
RWStructuredBuffer<uint> output : register(u0);
[numthreads(1,1,1)] void main(uint3 id : SV_GroupID) {
    output[base + id.x] = base + id.x + left + right;
}";
    let code = crate::host::compile(source, s!("main"), s!("cs_5_1")).unwrap();
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: code.as_ptr().cast(),
            BytecodeLength: code.len(),
        },
        ..Default::default()
    };
    // SAFETY: matching live root and bytecode.
    let pipeline: ID3D12PipelineState =
        unsafe { device.CreateComputePipelineState(&desc) }.unwrap();
    drop(ManuallyDrop::into_inner(desc.pRootSignature));
    let based_signature = split_signature(&device, &root, (0, 1)).unwrap();
    let dispatch = D3D12_INDIRECT_ARGUMENT_DESC {
        Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH,
        ..Default::default()
    };
    let mut fallback = None;
    // SAFETY: a dispatch-only signature does not refer to a root signature.
    unsafe {
        device.CreateCommandSignature(
            &D3D12_COMMAND_SIGNATURE_DESC {
                ByteStride: PART_BYTES as u32,
                NumArgumentDescs: 1,
                pArgumentDescs: &dispatch,
                NodeMask: 0,
            },
            None::<&ID3D12RootSignature>,
            &mut fallback,
        )
    }
    .unwrap();
    let fallback: ID3D12CommandSignature = fallback.unwrap();

    // The signature cache belongs to its HostPipeline: a failed optional
    // creation must not prevent a later pipeline/root from trying again.
    assert!(split_signature(&device, &root, (0, 3)).is_err());
    // The preceding deliberately invalid root dword is expected to emit an
    // error. Start the validation window after that refusal was exercised.
    if let Some(messages) = &messages {
        // SAFETY: owned info queue, no concurrent device work in this test.
        unsafe { messages.ClearStoredMessages() };
    }

    for groups in [0u32, 1, PART, PART + 1, 115_200, PART * SPLIT, u32::MAX] {
        let expected_groups = if groups <= PART * SPLIT { groups } else { PART };
        let words = (expected_groups as usize + 1).max(1);
        for based in [false, true] {
            let stride = if based { BASED_PART_BYTES } else { PART_BYTES };
            let input = upload(&device, &[groups, 1, 1]);
            let zeros = upload(&device, &vec![0; words.max(64)]);
            let budget = buffer(
                &device,
                D3D12_HEAP_TYPE_DEFAULT,
                256,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let args = buffer(
                &device,
                D3D12_HEAP_TYPE_DEFAULT,
                stride * u64::from(SPLIT) + 16,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            let output = buffer(
                &device,
                D3D12_HEAP_TYPE_DEFAULT,
                words as u64 * 4,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let args_readback = buffer(
                &device,
                D3D12_HEAP_TYPE_READBACK,
                48,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let output_readback = buffer(
                &device,
                D3D12_HEAP_TYPE_READBACK,
                words as u64 * 4,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            let budget_readback = buffer(
                &device,
                D3D12_HEAP_TYPE_READBACK,
                256,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            // SAFETY: all resources, allocator and list live through submit's fence wait.
            unsafe {
                let allocator: ID3D12CommandAllocator = device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .unwrap();
                let list: ID3D12GraphicsCommandList = device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .unwrap();
                list.CopyBufferRegion(&budget, 0, &zeros, 0, 256);
                list.CopyBufferRegion(&output, 0, &zeros, 0, words as u64 * 4);
                list.ResourceBarrier(&[
                    crate::host::transition(
                        &budget,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    ),
                    crate::host::transition(
                        &output,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    ),
                ]);
                let how = IN_PARTS | if based { GROUP_BASE } else { 0 };
                // Reject a short destination and a source range beyond the input, without recording.
                assert!(!record_clamp_at(
                    &clamp,
                    &list,
                    (&args, 16),
                    budget.GetGPUVirtualAddress(),
                    (&input, 4),
                    None,
                    (2, 12, 1),
                    how
                ));
                assert!(!record_clamp_at(
                    &clamp,
                    &list,
                    (&args, 20),
                    budget.GetGPUVirtualAddress(),
                    (&input, 0),
                    None,
                    (2, 12, 1),
                    how
                ));
                assert!(record_clamp_at(
                    &clamp,
                    &list,
                    (&args, 16),
                    budget.GetGPUVirtualAddress(),
                    (&input, 0),
                    None,
                    (2, 12, 1),
                    how
                ));
                list.ResourceBarrier(&[crate::host::transition(
                    &args,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
                )]);
                list.SetComputeRootSignature(&root);
                list.SetPipelineState(&pipeline);
                let constants = [7u32, 0, 11];
                list.SetComputeRoot32BitConstants(0, 3, constants.as_ptr().cast(), 0);
                list.SetComputeRootUnorderedAccessView(1, output.GetGPUVirtualAddress());
                if based {
                    list.ExecuteIndirect(&based_signature, SPLIT, &args, 16, None, 0);
                    // ExecuteIndirect resets the modified dword to zero. Adjacent
                    // root constants must remain 7 and 11 for the final dispatch.
                } else {
                    for part in 0..SPLIT {
                        list.SetComputeRoot32BitConstant(0, part * PART, 1);
                        list.ExecuteIndirect(
                            &fallback,
                            1,
                            &args,
                            16 + u64::from(part) * stride,
                            None,
                            0,
                        );
                    }
                    list.SetComputeRoot32BitConstant(0, 0, 1);
                }
                // Order overlapping writes, then check the reset base with one direct group.
                let uav = D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                            pResource: ManuallyDrop::new(Some(output.clone())),
                        }),
                    },
                    ..Default::default()
                };
                list.ResourceBarrier(std::slice::from_ref(&uav));
                let uav = ManuallyDrop::into_inner(uav.Anonymous.UAV);
                drop(ManuallyDrop::into_inner(uav.pResource));
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[
                    crate::host::transition(
                        &args,
                        D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    ),
                    crate::host::transition(
                        &output,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    ),
                    crate::host::transition(
                        &budget,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    ),
                ]);
                list.CopyBufferRegion(&args_readback, 0, &args, 16, stride * u64::from(SPLIT));
                list.CopyBufferRegion(&output_readback, 0, &output, 0, words as u64 * 4);
                list.CopyBufferRegion(&budget_readback, 0, &budget, 0, 256);
                submit(&device, &list);
            }
            let args = read(&args_readback, stride as usize / 4 * SPLIT as usize);
            let expected_args: Vec<u32> = (0..SPLIT)
                .flat_map(|part| {
                    let mut words = Vec::new();
                    if based {
                        words.push(part * PART);
                    }
                    words.extend([expected_groups.saturating_sub(part * PART).min(PART), 1, 1]);
                    words
                })
                .collect();
            assert_eq!(args, expected_args, "groups={groups}, based={based}");
            let output = read(&output_readback, words);
            assert_eq!(output[0], 18, "root dword reset and adjacent words");
            for i in 1..expected_groups as usize {
                assert_eq!(output[i], i as u32 + 18, "group {i}");
            }
            if expected_groups != 0 {
                assert_eq!(output[expected_groups as usize], 0, "bounded write");
            }
            assert_eq!(read(&budget_readback, 64)[0], expected_groups * 64);
        }
    }
    if let Some(messages) = messages {
        // SAFETY: plain info queue queries into correctly sized storage.
        unsafe {
            let count = messages.GetNumStoredMessagesAllowedByRetrievalFilter();
            for i in 0..count {
                let mut size = 0;
                messages.GetMessage(i, None, &mut size).unwrap();
                let mut storage = vec![0u64; size.div_ceil(8)];
                let message = storage.as_mut_ptr().cast::<D3D12_MESSAGE>();
                messages.GetMessage(i, Some(message), &mut size).unwrap();
                let message = &*message;
                let text = std::slice::from_raw_parts(
                    message.pDescription.cast::<u8>(),
                    message.DescriptionByteLength,
                );
                assert!(
                    message.Severity != D3D12_MESSAGE_SEVERITY_ERROR
                        && message.Severity != D3D12_MESSAGE_SEVERITY_CORRUPTION,
                    "D3D12 {:?}: {}",
                    message.ID,
                    String::from_utf8_lossy(text)
                );
            }
            eprintln!("D3D12 debug messages checked: {count}, errors: 0");
        }
    }
}
