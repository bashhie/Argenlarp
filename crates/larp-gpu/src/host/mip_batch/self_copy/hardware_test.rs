use super::*;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

/// Runs in isolation so enabling the debug layer always precedes device creation.
#[test]
#[ignore = "requires native D3D12 hardware and the debug layer"]
fn native_same_texture_copy_waves_match_sequential_bytes() {
    let mut debug: Option<ID3D12Debug> = None;
    // SAFETY: object creation and debug-layer setup before any device exists.
    unsafe {
        D3D12GetDebugInterface(&mut debug).unwrap();
        debug.unwrap().EnableDebugLayer();
    }
    let mut device = None;
    unsafe {
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
    }
    let device: ID3D12Device = device.unwrap();
    let info: ID3D12InfoQueue = device.cast().unwrap();
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 4,
        Height: 4,
        DepthOrArraySize: 6,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let make = |desc: &D3D12_RESOURCE_DESC, heap_type, state| {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: heap_type,
            ..Default::default()
        };
        let mut r: Option<ID3D12Resource> = None;
        unsafe {
            device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut r)
                .unwrap();
        }
        r.unwrap()
    };
    let texture = make(
        &desc,
        D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let mut footprints = [D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); 6];
    let mut bytes = 0;
    unsafe {
        device.GetCopyableFootprints(
            &desc,
            0,
            6,
            0,
            Some(footprints.as_mut_ptr()),
            None,
            None,
            Some(&mut bytes),
        );
    }
    let buffer_desc = D3D12_RESOURCE_DESC {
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
        ..Default::default()
    };
    let upload = make(
        &buffer_desc,
        D3D12_HEAP_TYPE_UPLOAD,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    );
    let readback = make(
        &buffer_desc,
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let pairs = [
        (0, 1),
        (0, 2),
        (3, 4),
        (1, 3),
        (3, 5),
        (5, 2),
        (2, 0),
        (0, 0),
    ];
    let mut expected = [11u8, 22, 33, 44, 55, 66];
    let mut mapped = std::ptr::null_mut();
    unsafe {
        upload.Map(0, None, Some(&mut mapped)).unwrap();
        for (i, f) in footprints.iter().enumerate() {
            for row in 0..4 {
                std::ptr::write_bytes(
                    mapped
                        .cast::<u8>()
                        .add(f.Offset as usize + row * f.Footprint.RowPitch as usize),
                    expected[i],
                    16,
                );
            }
        }
        upload.Unmap(0, None);
    }
    let queue: ID3D12CommandQueue = unsafe {
        device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap()
    };
    let allocator: ID3D12CommandAllocator = unsafe {
        device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap()
    };
    let list: ID3D12GraphicsCommandList = unsafe {
        device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .unwrap()
    };
    let tex = |subresource| D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(&texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: subresource,
        },
    };
    let buf = |resource: &ID3D12Resource, footprint| D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(resource) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: footprint,
        },
    };
    unsafe {
        for (i, &f) in footprints.iter().enumerate() {
            list.CopyTextureRegion(&tex(i as u32), 0, 0, 0, &buf(&upload, f), None);
        }
    }
    // Exercise both resting states, including omitted no-op transitions.
    let mut scratch = Subresources::default();
    let (mut before, mut after) = (Vec::new(), Vec::new());
    copy_subresources(
        &list,
        &texture,
        D3D12_RESOURCE_STATE_COPY_DEST,
        &pairs,
        &mut scratch,
        &mut before,
        &mut after,
    );
    for &(s, d) in &pairs {
        expected[d as usize] = expected[s as usize];
    }
    unsafe {
        list.ResourceBarrier(&[crate::host::transition(
            &texture,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
    }
    let pairs = [(4, 5), (4, 2), (2, 1), (0, 3), (3, 0), (0, 0)];
    copy_subresources(
        &list,
        &texture,
        D3D12_RESOURCE_STATE_COPY_SOURCE,
        &pairs,
        &mut scratch,
        &mut before,
        &mut after,
    );
    for &(s, d) in &pairs {
        expected[d as usize] = expected[s as usize];
    }
    unsafe {
        for (i, &f) in footprints.iter().enumerate() {
            list.CopyTextureRegion(&buf(&readback, f), 0, 0, 0, &tex(i as u32), None);
        }
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        queue.Signal(&fence, 1).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        assert_eq!(WaitForSingleObject(event, 10_000), WAIT_OBJECT_0);
        CloseHandle(event).unwrap();
        device.GetDeviceRemovedReason().unwrap();
        readback.Map(0, None, Some(&mut mapped)).unwrap();
        for (i, f) in footprints.iter().enumerate() {
            for row in 0..4 {
                let pixels = std::slice::from_raw_parts(
                    mapped
                        .cast::<u8>()
                        .add(f.Offset as usize + row * f.Footprint.RowPitch as usize),
                    16,
                );
                assert!(
                    pixels.iter().all(|&p| p == expected[i]),
                    "slice {i}, row {row}"
                );
            }
        }
        readback.Unmap(0, None);
        for i in 0..info.GetNumStoredMessages() {
            let mut bytes = 0;
            let _ = info.GetMessage(i, None, &mut bytes);
            let mut storage = vec![0u64; bytes.div_ceil(8)];
            let message = storage.as_mut_ptr().cast::<D3D12_MESSAGE>();
            info.GetMessage(i, Some(message), &mut bytes).unwrap();
            assert!(
                (*message).Severity != D3D12_MESSAGE_SEVERITY_ERROR
                    && (*message).Severity != D3D12_MESSAGE_SEVERITY_CORRUPTION,
                "debug layer: {}",
                std::ffi::CStr::from_ptr((*message).pDescription.cast()).to_string_lossy()
            );
        }
    }
    eprintln!(
        "same-texture waves: all 384 pixel bytes match sequential copies; debug layer has no errors"
    );
}

#[test]
#[ignore = "native D3D12 timestamp A/B benchmark; execute separately from gameplay measurement"]
fn native_copy_wave_timestamp_comparison() {
    let mut device = None;
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap() };
    let device: ID3D12Device = device.unwrap();
    let make = |desc: &D3D12_RESOURCE_DESC, heap, state| {
        let mut resource: Option<ID3D12Resource> = None;
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: heap,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                desc,
                state,
                None,
                &mut resource,
            )
        }
        .unwrap();
        resource.unwrap()
    };
    let texture_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 256,
        Height: 256,
        DepthOrArraySize: 6,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let texture = make(
        &texture_desc,
        D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let mut footprints = [D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); 6];
    let mut size = 0;
    unsafe {
        device.GetCopyableFootprints(
            &texture_desc,
            0,
            6,
            0,
            Some(footprints.as_mut_ptr()),
            None,
            None,
            Some(&mut size),
        );
    }
    let buffer_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let upload = make(
        &buffer_desc,
        D3D12_HEAP_TYPE_UPLOAD,
        D3D12_RESOURCE_STATE_GENERIC_READ,
    );
    let back = make(
        &buffer_desc,
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let times = make(
        &D3D12_RESOURCE_DESC {
            Width: 64,
            ..buffer_desc
        },
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let mut scratch = Subresources::default();
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let pairs = [(0, 1), (0, 2), (0, 3), (0, 4), (0, 5)];
    unsafe {
        let mut mapped = std::ptr::null_mut();
        upload.Map(0, None, Some(&mut mapped)).unwrap();
        std::ptr::write_bytes(mapped.cast::<u8>(), 11, size as usize);
        upload.Unmap(0, None);
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .unwrap();
        let mut queries: Option<ID3D12QueryHeap> = None;
        device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                    Count: 8,
                    NodeMask: 0,
                },
                &mut queries,
            )
            .unwrap();
        let queries = queries.unwrap();
        let location = |sub| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: sub,
            },
        };
        let footprint = |resource: &ID3D12Resource, f| D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(resource),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: f },
        };
        for (i, &f) in footprints.iter().enumerate() {
            list.CopyTextureRegion(&location(i as u32), 0, 0, 0, &footprint(&upload, f), None);
        }
        let mut cpu_ns = [0u128; 4];
        // Alternate old/new twice; every sample copies the same source to the
        // same five 256x256 slices 128 times. Upload/readback are outside timing.
        for sample in 0..4u32 {
            list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 2 * sample);
            let started = std::time::Instant::now();
            for _ in 0..128 {
                if sample % 2 == 1 {
                    copy_subresources(
                        &list,
                        &texture,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        &pairs,
                        &mut scratch,
                        &mut before,
                        &mut after,
                    );
                } else {
                    for &(source, destination) in &pairs {
                        let mut there = crate::host::transition(
                            &texture,
                            D3D12_RESOURCE_STATE_COPY_DEST,
                            D3D12_RESOURCE_STATE_COPY_SOURCE,
                        );
                        let mut back = crate::host::transition(
                            &texture,
                            D3D12_RESOURCE_STATE_COPY_SOURCE,
                            D3D12_RESOURCE_STATE_COPY_DEST,
                        );
                        (*there.Anonymous.Transition).Subresource = source;
                        (*back.Anonymous.Transition).Subresource = source;
                        list.ResourceBarrier(&[there]);
                        list.CopyTextureRegion(
                            &location(destination),
                            0,
                            0,
                            0,
                            &location(source),
                            None,
                        );
                        list.ResourceBarrier(&[back]);
                    }
                }
            }
            cpu_ns[sample as usize] = started.elapsed().as_nanos();
            list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 2 * sample + 1);
        }
        list.ResolveQueryData(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 8, &times, 0);
        list.ResourceBarrier(&[crate::host::transition(
            &texture,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
        for (i, &f) in footprints.iter().enumerate() {
            list.CopyTextureRegion(&footprint(&back, f), 0, 0, 0, &location(i as u32), None);
        }
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        queue.Signal(&fence, 1).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        assert_eq!(WaitForSingleObject(event, 30000), WAIT_OBJECT_0);
        CloseHandle(event).unwrap();
        device.GetDeviceRemovedReason().unwrap();
        times
            .Map(
                0,
                Some(&D3D12_RANGE { Begin: 0, End: 64 }),
                Some(&mut mapped),
            )
            .unwrap();
        let timestamps = mapped.cast::<[u64; 8]>().read_unaligned();
        times.Unmap(0, None);
        let frequency = queue.GetTimestampFrequency().unwrap();
        eprintln!("variant,sample,copies,megabytes,gpu_ms,cpu_record_ms");
        for sample in 0..4usize {
            let ms = (timestamps[2 * sample + 1] - timestamps[2 * sample]) as f64 * 1000.0
                / frequency as f64;
            eprintln!(
                "{},{},640,160,{ms:.4},{:.4}",
                if sample % 2 == 0 {
                    "previous"
                } else {
                    "batched"
                },
                sample,
                cpu_ns[sample] as f64 / 1e6
            );
        }
        back.Map(
            0,
            Some(&D3D12_RANGE {
                Begin: 0,
                End: size as usize,
            }),
            Some(&mut mapped),
        )
        .unwrap();
        assert!(
            std::slice::from_raw_parts(mapped.cast::<u8>(), size as usize)
                .iter()
                .all(|&b| b == 11)
        );
        back.Unmap(0, None);
        eprintln!(
            "TESTED: all six texture slices match after identical old/batched copy workloads"
        );
    }
}
