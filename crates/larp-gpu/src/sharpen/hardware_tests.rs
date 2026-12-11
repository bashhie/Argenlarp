use super::*;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

#[test]
#[ignore = "requires native D3D12 hardware; executes the production HDR arithmetic and reads back results"]
fn hdr_negative_luminance_and_nonfinite_channels_remain_valid_on_gpu() {
    crate::host::wait_test_support::prepare_agility();
    let host = crate::host::host().expect("D3D12 hardware");
    let device = &host.device;
    let functions = NIS_SCALER.split_once("NVB isFiniteNVF").unwrap().1;
    let functions = format!(
        "NVB isFiniteNVF{}",
        functions.split_once("NVF getYLinear").unwrap().0
    );
    let code = format!(
        r#"
#define NVF float
#define NVF3 float3
#define NVB bool
#define NIS_HLSL 1
#define NIS_HDR_MODE 1
#define NIS_HDR_MODE_LINEAR 1
#define NIS_HDR_MODE_PQ 2
static const float kHDRCompressionFactor = 0.282842712;
{functions}
RWByteAddressBuffer result : register(u0);
cbuffer Inputs : register(b0) {{ uint4 values[4]; }}
[numthreads(4,1,1)]
void main(uint3 id:SV_DispatchThreadID) {{
    float3 input = asfloat(values[id.x].xyz);
    result.Store4(16 * id.x, asuint(float4(sanitizeLinearRGB(input), getY(input))));
}}
"#
    );
    let code = crate::host::compile(
        &code,
        windows::core::s!("main"),
        windows::core::s!("cs_5_1"),
    )
    .unwrap();
    let root = crate::host::root_signature_from_params(
        device,
        &[
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
            crate::host::root_param_constants(0, 16),
        ],
    )
    .unwrap();
    let pso: ID3D12PipelineState = unsafe {
        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: code.as_ptr().cast(),
                BytecodeLength: code.len(),
            },
            ..Default::default()
        })
    }
    .unwrap();
    let make = |heap, flags, state| {
        let mut resource: Option<ID3D12Resource> = None;
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: heap,
                    CreationNodeMask: 1,
                    VisibleNodeMask: 1,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: 64,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Flags: flags,
                    ..Default::default()
                },
                state,
                None,
                &mut resource,
            )
        }
        .unwrap();
        resource.unwrap()
    };
    let output = make(
        D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
    );
    let back = make(
        D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST,
    );
    let inputs = [
        [-0.5f32, 0.05, 0.0, 0.0],
        [-0.25, 1.0, 0.5, 0.0],
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0],
        [100000.0, -100000.0, 12.5, 0.0],
    ];
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pso)
            .unwrap();
        list.SetComputeRootSignature(&root);
        list.SetComputeRootUnorderedAccessView(0, output.GetGPUVirtualAddress());
        list.SetComputeRoot32BitConstants(1, 16, inputs.as_ptr().cast(), 0);
        list.Dispatch(1, 1, 1);
        list.ResourceBarrier(&[crate::host::transition(
            &output,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
        list.CopyBufferRegion(&back, 0, &output, 0, 64);
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        queue.Signal(&fence, 1).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        assert_eq!(WaitForSingleObject(event, 10000), WAIT_OBJECT_0);
        CloseHandle(event).unwrap();
        device.GetDeviceRemovedReason().unwrap();
        let mut mapped = std::ptr::null_mut();
        back.Map(
            0,
            Some(&D3D12_RANGE { Begin: 0, End: 64 }),
            Some(&mut mapped),
        )
        .unwrap();
        let actual = mapped.cast::<[[f32; 4]; 4]>().read_unaligned();
        back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        assert!(actual.iter().flatten().all(|v| v.is_finite()), "{actual:?}");
        assert_eq!(actual[0], [-0.5, 0.05, 0.0, 0.0]);
        assert_eq!(&actual[1][..3], &[-0.25, 1.0, 0.5]);
        assert!(actual[1][3] > 0.0);
        assert_eq!(actual[2], [0.0; 4]);
        assert_eq!(&actual[3][..3], &[65504.0, -65504.0, 12.5]);
        eprintln!(
            "TESTED: native HDR arithmetic preserves signed channels, rejects NaN/Inf and clamps only to FP16 range: {actual:?}"
        );
    }
}
