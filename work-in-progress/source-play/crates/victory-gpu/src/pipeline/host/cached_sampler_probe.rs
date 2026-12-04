use std::path::Path;
use std::process::Command;

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, s};

use super::*;

const CHILD_MODE: &str = "VICTORY_TEST_CACHED_SAMPLER_MODE";
const BLOB_PATH: &str = "VICTORY_TEST_CACHED_SAMPLER_PATH";

const SAMPLE: &str = r#"
Texture2D<float4> input : register(t0);
SamplerState border : register(s0);
RWByteAddressBuffer output : register(u0);
[numthreads(1, 1, 1)]
void main() {
    output.Store(0, (uint)(255.0 * input.SampleLevel(border, float2(-0.5, -0.5), 0).x + 0.5));
}
"#;

#[test]
#[ignore = "creates native D3D12 pipelines in separate processes"]
fn cached_static_sampler_survives_reordered_process() {
    if let Some(mode) = std::env::var_os(CHILD_MODE) {
        let path = std::env::var_os(BLOB_PATH).expect("cached sampler probe path");
        probe(Path::new(&path), mode == "write");
        return;
    }

    let temp = tempfile::tempdir().expect("cached sampler probe directory");
    let path = temp.path().join("sampler-pipeline.bin");
    let exe = std::env::current_exe().expect("cached sampler probe executable");
    for mode in ["write", "read"] {
        let output = Command::new(&exe)
            .args([
                "--ignored", "--exact", "pipeline::host::cached_sampler_probe::cached_static_sampler_survives_reordered_process",
                "--nocapture", "--test-threads=1",
            ])
            .env(CHILD_MODE, mode)
            .env(BLOB_PATH, &path)
            .env("VICTORY_D3D12_WARP", "0")
            .output()
            .expect("cached sampler probe child");
        assert!(
            output.status.success(),
            "{mode} child failed\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"), "no probe ran in the {mode} child");
        print!("{}", String::from_utf8_lossy(&output.stdout));
    }
}

fn probe(path: &Path, write: bool) {
    let host = crate::host::host().expect("native D3D12 host");
    let shader = crate::host::compile(SAMPLE, s!("main"), s!("cs_5_1")).expect("compile border sampler shader");
    if !write {
        let (black, pso) = make(host, &shader, D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK, &[]);
        assert_eq!(sample(host, &black, &pso), 0, "black sampler installed first in the reader");
    }

    let bytes = if write { Vec::new() } else { std::fs::read(path).expect("read the writer's cached PSO") };
    let start = std::time::Instant::now();
    let (white, pso) = make(host, &shader, D3D12_STATIC_BORDER_COLOR_OPAQUE_WHITE, &bytes);
    let made = start.elapsed();
    assert_eq!(sample(host, &white, &pso), 255, "white sampler after pipeline creation");
    if write {
        // SAFETY: read the blob's bytes while the blob is held.
        let blob = unsafe { pso.GetCachedBlob() }.expect("read cached pipeline blob");
        let (data, size) = unsafe { (blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
        assert!(!data.is_null() && size != 0, "the driver returned no cached bytes");
        let bytes = unsafe { std::slice::from_raw_parts(data, size) };
        std::fs::write(path, bytes).expect("persist the writer's cached PSO");
        println!("fresh white sampler returned 255, created in {made:?}, cached {} bytes", bytes.len());
    } else {
        assert!(!bytes.is_empty(), "the reader had no cached bytes");
        println!("cached white sampler returned 255 after creating the black sampler, created in {made:?}, loaded {} bytes", bytes.len());
    }
}

fn make(
    host: &crate::host::Host,
    shader: &[u8],
    border: D3D12_STATIC_BORDER_COLOR,
    bytes: &[u8],
) -> (ID3D12RootSignature, ID3D12PipelineState) {
    let range = D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        ..Default::default()
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &range },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1::default() },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_BORDER,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_BORDER,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_BORDER,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        BorderColor: border,
        MaxLOD: f32::MAX,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let (root, _) = root_signature(&host.device, &params, &[sampler], true).expect("border sampler root signature");
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: borrowed root, which stays alive through the D3D call.
        pRootSignature: unsafe { std::mem::transmute_copy(&root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: shader.as_ptr().cast(), BytecodeLength: shader.len() },
        CachedPSO: if bytes.is_empty() { D3D12_CACHED_PIPELINE_STATE::default() } else {
            D3D12_CACHED_PIPELINE_STATE { pCachedBlob: bytes.as_ptr().cast(), CachedBlobSizeInBytes: bytes.len() }
        },
        ..Default::default()
    };
    // SAFETY: root, shader and optional cached bytes stay live.
    let pipeline = unsafe { host.device.CreateComputePipelineState(&desc) }.expect("create border sampler pipeline");
    (root, pipeline)
}

fn sample(host: &crate::host::Host, root: &ID3D12RootSignature, pso: &ID3D12PipelineState) -> u32 {
    let device = &host.device;
    let texture_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 1,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    // SAFETY: one live texture, descriptor, UAV and readback buffer through the queue fence.
    unsafe {
        let mut texture: Option<ID3D12Resource> = None;
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &texture_desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut texture,
        ).unwrap();
        let texture = texture.unwrap();
        // A clamp sampler would see 73 instead of either border color.
        let (texel, texel_data) = host.upload_buffer(256).expect("sampler input texel");
        texel_data.write_bytes(73, 256);
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        }).unwrap();
        device.CreateShaderResourceView(&texture, None, heap.GetCPUDescriptorHandleForHeapStart());
        let output = host.uav_buffer(4).expect("sampler output buffer");
        let (readback, data) = host.shared_buffer(4).expect("sampler readback buffer");
        let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() }).unwrap();
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind).unwrap();
        let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &allocator, pso).unwrap();
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&texel),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: texture_desc.Format, Width: 1, Height: 1, Depth: 1, RowPitch: 256,
                    },
                },
            },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        list.ResourceBarrier(&[crate::host::transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        list.SetComputeRootSignature(root);
        list.SetDescriptorHeaps(&[Some(heap.clone())]);
        list.SetComputeRootDescriptorTable(0, heap.GetGPUDescriptorHandleForHeapStart());
        list.SetComputeRootUnorderedAccessView(1, output.GetGPUVirtualAddress());
        list.ResourceBarrier(&[crate::host::transition(&output, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
        list.Dispatch(1, 1, 1);
        list.ResourceBarrier(&[crate::host::transition(&output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&readback, 0, &output, 0, 4);
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.Signal(&fence, 1).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        let waited = fence.SetEventOnCompletion(1, event).map(|()| WaitForSingleObject(event, 10_000));
        CloseHandle(event).unwrap();
        assert_eq!(waited.unwrap(), WAIT_OBJECT_0, "border sampler dispatch timed out");
        device.GetDeviceRemovedReason().unwrap();
        data.cast::<u32>().read_unaligned()
    }
}
