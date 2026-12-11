use super::*;
use std::mem::size_of_val;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

#[test]
#[ignore = "requires a D3D12 adapter; copies data through placed upload, local and readback buffers"]
fn placed_buffer_reuse_preserves_gpu_copy_data_and_alignment() {
    crate::host::wait_test_support::prepare_agility();
    let host = crate::host::host().expect("D3D12 host");
    let device = &host.device;
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    let mut rt = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    unsafe {
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            )
            .unwrap();
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                (&raw mut rt).cast(),
                size_of_val(&rt) as u32,
            )
            .unwrap();
    }
    let mut shader_model = None;
    for highest in [
        D3D_SHADER_MODEL_6_9,
        D3D_SHADER_MODEL_6_8,
        D3D_SHADER_MODEL_6_7,
        D3D_SHADER_MODEL_6_6,
    ] {
        let mut query = D3D12_FEATURE_DATA_SHADER_MODEL {
            HighestShaderModel: highest,
        };
        if unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_SHADER_MODEL,
                (&raw mut query).cast(),
                size_of_val(&query) as u32,
            )
        }
        .is_ok()
        {
            shader_model = Some(query.HighestShaderModel.0);
            break;
        }
    }
    eprintln!(
        "native adapter: dedicated_bytes={} memory={:?} binding_tier={} dxr_tier={} shader_model={shader_model:?}",
        host.adapter_memory(),
        host.video_memory(),
        options.ResourceBindingTier.0,
        rt.RaytracingTier.0
    );
    let queue: ID3D12CommandQueue =
        unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()) }.unwrap();
    let info = device.cast::<ID3D12InfoQueue>().ok();
    eprintln!(
        "placed buffer test: D3D12 debug layer available: {}",
        info.is_some()
    );
    if let Some(info) = &info {
        unsafe {
            info.ClearStoredMessages();
        }
    }
    const WORDS: usize = 1024;
    const BYTES: u64 = (WORDS * size_of::<u32>()) as u64;
    for round in 0..3u32 {
        let upload = buffer(
            device,
            Kind::Upload,
            crate::hostmem::Pool::Upload,
            BYTES * 2,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_RESOURCE_FLAG_NONE,
        )
        .unwrap();
        let first = buffer(
            device,
            Kind::Card,
            crate::hostmem::Pool::Bind,
            BYTES,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        )
        .unwrap();
        let second = buffer(
            device,
            Kind::Card,
            crate::hostmem::Pool::Bind,
            BYTES,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        )
        .unwrap();
        let back = buffer(
            device,
            Kind::ReadBack,
            crate::hostmem::Pool::ReadBack,
            BYTES * 2,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_FLAG_NONE,
        )
        .unwrap();
        let expected: Vec<_> = (0..WORDS * 2)
            .map(|i| (i as u32).wrapping_mul(31).wrapping_add(round * 100_003))
            .collect();
        unsafe {
            assert_eq!(first.GetGPUVirtualAddress() % STEP, 0);
            assert_eq!(second.GetGPUVirtualAddress() % STEP, 0);
            assert_ne!(first.GetGPUVirtualAddress(), second.GetGPUVirtualAddress());
            let mut mapped = std::ptr::null_mut();
            upload
                .Map(
                    0,
                    Some(&D3D12_RANGE { Begin: 0, End: 0 }),
                    Some(&mut mapped),
                )
                .unwrap();
            std::ptr::copy_nonoverlapping(expected.as_ptr(), mapped.cast::<u32>(), expected.len());
            upload.Unmap(
                0,
                Some(&D3D12_RANGE {
                    Begin: 0,
                    End: (BYTES * 2) as usize,
                }),
            );
            let allocator: ID3D12CommandAllocator = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .unwrap();
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                .unwrap();
            list.CopyBufferRegion(&first, 0, &upload, 0, BYTES);
            list.CopyBufferRegion(&second, 0, &upload, BYTES, BYTES);
            list.ResourceBarrier(&[
                crate::host::transition(
                    &first,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                ),
                crate::host::transition(
                    &second,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                ),
            ]);
            list.CopyBufferRegion(&back, 0, &first, 0, BYTES);
            list.CopyBufferRegion(&back, BYTES, &second, 0, BYTES);
            list.Close().unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let event = CreateEventW(None, false, false, None).unwrap();
            fence.SetEventOnCompletion(1, event).unwrap();
            let command = list.cast().unwrap();
            queue.ExecuteCommandLists(&[Some(command)]);
            if let Err(error) = queue.Signal(&fence, 1) {
                crate::host::fail(format_args!(
                    "placed-buffer test fence signal failed: {error}"
                ));
            }
            let waited = WaitForSingleObject(event, 10_000);
            let _ = CloseHandle(event);
            if waited != WAIT_OBJECT_0 {
                // Do not unwind and release buffers still read by the GPU.
                crate::host::fail(format_args!(
                    "placed-buffer test GPU fence did not complete: {waited:?}"
                ));
            }
            device.GetDeviceRemovedReason().unwrap();
            let mut data = std::ptr::null_mut();
            back.Map(
                0,
                Some(&D3D12_RANGE {
                    Begin: 0,
                    End: (BYTES * 2) as usize,
                }),
                Some(&mut data),
            )
            .unwrap();
            let actual = std::slice::from_raw_parts(data.cast::<u32>(), WORDS * 2);
            assert_eq!(actual, expected);
            back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            // Allocator, command list and resources drop after the fence.
        }
    }
    if let Some(info) = info {
        let mut errors = Vec::new();
        unsafe {
            for i in 0..info.GetNumStoredMessagesAllowedByRetrievalFilter() {
                let mut bytes = 0;
                info.GetMessage(i, None, &mut bytes).unwrap();
                let mut data = vec![0u64; bytes.div_ceil(8)];
                let message = data.as_mut_ptr().cast::<D3D12_MESSAGE>();
                info.GetMessage(i, Some(message), &mut bytes).unwrap();
                let message = &*message;
                if matches!(
                    message.Severity,
                    D3D12_MESSAGE_SEVERITY_ERROR | D3D12_MESSAGE_SEVERITY_CORRUPTION
                ) {
                    errors.push(
                        std::ffi::CStr::from_ptr(message.pDescription.cast())
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
        assert!(errors.is_empty(), "D3D12 debug-layer errors: {errors:?}");
    }
}
