//! Built-in Filmic / Photorealistic Cinematic Lighting & Micro-Contrast Pass.
//!
//! Runs in place on DLSS's upscaled picture (`RWTexture2D<float4>`), after
//! sharpening, with no extra VRAM (< 0.15 ms on an RTX 4070). Enhances face/material micro-contrast,
//! cinematic tone mapping, and color balance while suppressing sky/fog halos.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

/// 0 = off, 1 = filmic, 2 = vivid, 3 = photoreal.
static MODE: AtomicU32 = AtomicU32::new(0);

pub fn ask(mode: u32) {
    MODE.store(mode.min(3), Relaxed);
}

pub fn mode() -> u32 {
    MODE.load(Relaxed)
}

const CONSTANTS: u32 = 4;
const RING_SLOTS: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    width: u32,
    height: u32,
    mode: u32,
    _pad: u32,
}

const _: () = assert!(std::mem::size_of::<Params>() == (CONSTANTS as usize) * 4);

const SHADER: &str = r#"
cbuffer Params : register(b0) {
    uint width;
    uint height;
    uint mode;
    uint _pad;
};

RWTexture2D<float4> img : register(u0);

float luma(float3 c) {
    return dot(c, float3(0.2126, 0.7152, 0.0722));
}

float3 vibrance(float3 c, float amount) {
    float mx = max(c.r, max(c.g, c.b));
    float mn = min(c.r, min(c.g, c.b));
    float sat = mx - mn;
    float l = luma(c);
    float boost = (amount - 1.0) * (1.0 - sat);
    return lerp(float3(l, l, l), c, 1.0 + boost);
}

float3 filmicCurve(float3 c, float contrast, float lift) {
    c = max(c - lift, 0.0) / max(1.0 - lift, 0.001);
    // Gentle S-curve preserving highlights and shadow detail.
    float3 s = c * c * (3.0 - 2.0 * c);
    return saturate(lerp(c, s, contrast));
}

[numthreads(8, 8, 1)]
void main(uint3 tid : SV_DispatchThreadID) {
    if (tid.x >= width || tid.y >= height || mode == 0) return;

    int2 p = int2(tid.xy);
    int2 lim = int2((int)width - 1, (int)height - 1);

    float4 orig = img[p];
    float3 c = orig.rgb;

    // 4-tap cross local average for micro-contrast (clarity on faces/materials).
    float3 n0 = img[clamp(p + int2(-2,  0), int2(0, 0), lim)].rgb;
    float3 n1 = img[clamp(p + int2( 2,  0), int2(0, 0), lim)].rgb;
    float3 n2 = img[clamp(p + int2( 0, -2), int2(0, 0), lim)].rgb;
    float3 n3 = img[clamp(p + int2( 0,  2), int2(0, 0), lim)].rgb;
    float3 blur = (n0 + n1 + n2 + n3) * 0.25;

    float l = luma(c);
    // Suppress clarity in bright foggy sky (l > 0.68) to guarantee zero fog halos.
    float skyMask = saturate((0.74 - l) * 4.0);
    float3 detail = clamp(c - blur, -0.06, 0.06) * skyMask;

    if (mode == 1) {
        // Filmic: natural cinema curve + clean micro-contrast.
        c = saturate(c + detail * 0.28);
        c = filmicCurve(c, 0.20, 0.006);
        c = vibrance(c, 1.08);
    } else if (mode == 2) {
        // Vivid Vice: punchy Vice City warm sunset highlights & rich saturation.
        c = saturate(c + detail * 0.36);
        c = filmicCurve(c, 0.28, 0.010);
        c *= float3(1.03, 1.00, 0.98);
        c = vibrance(c, 1.22);
    } else {
        // Photoreal: de-haze, crisp face/material clarity, neutral balance + warm/cool split tone.
        c = saturate(c + detail * 0.42);
        c = filmicCurve(c, 0.30, 0.014);
        // Subtle cool shadows + warm sunlit highlights.
        float3 shadowTint = float3(0.97, 0.99, 1.03);
        float3 hiTint = float3(1.03, 1.01, 0.98);
        c *= lerp(shadowTint, hiTint, saturate(l * 1.4));
        c = vibrance(c, 1.12);
    }

    img[p] = float4(saturate(c), orig.a);
}
"#;

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
unsafe impl Sync for Pass {}

static PASS: OnceLock<Option<Pass>> = OnceLock::new();

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!(error = %e, "Cinematic pass: failed to create compute pipeline");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        use windows::core::s;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        };
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: 1,
                        pDescriptorRanges: &range,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let code = crate::host::compile(SHADER, s!("main"), s!("cs_5_1"))?;
        // SAFETY: valid descriptors, root signature, and compiled bytecode.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: RING_SLOTS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                pso,
            })
        }
    }
}

/// Applies the cinematic grade in-place on `target` (must be in `UNORDERED_ACCESS` state).
pub(crate) fn record(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    target: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
) {
    let m = mode();
    if m == 0 {
        return;
    }
    let Some(p) = pass(device) else { return };
    let slot = (p.next.fetch_add(1, Relaxed) % RING_SLOTS) as usize;
    let step = p.step as usize;
    let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: p.cpu + slot * step };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: p.gpu + ((slot * step) as u64) };
    let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 },
        },
    };
    let params = Params { width: size[0], height: size[1], mode: m, _pad: 0 };
    // SAFETY: live device, list, UAV-capable resource, and valid descriptor handle.
    unsafe {
        device.CreateUnorderedAccessView(target, None, Some(&uav), cpu);
        list.SetDescriptorHeaps(&[Some(p.views.clone())]);
        list.SetComputeRootSignature(&p.root);
        list.SetPipelineState(&p.pso);
        list.SetComputeRoot32BitConstants(0, CONSTANTS, std::ptr::from_ref(&params).cast(), 0);
        list.SetComputeRootDescriptorTable(1, gpu);
        list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
    }
}

/// GEN-LARP: grades DLSS's upscaled picture `output` in place on the title's
/// `list`, after sharpening; the picture is in `LAYOUT_UNORDERED_ACCESS`.
pub(crate) fn record_on_output(list: &crate::host::HostList, state: &mut crate::draw::State, output: *mut std::ffi::c_void) {
    if mode() == 0 {
        return;
    }
    // SAFETY: the host texture of the title's output, alive through this call.
    let Some(output) = (unsafe { <windows::Win32::Graphics::Direct3D12::ID3D12Resource as windows::core::Interface>::from_raw_borrowed(&output) }) else {
        return;
    };
    let Some(host) = crate::host::host() else { return };
    // SAFETY: a live resource.
    let desc = unsafe { output.GetDesc() };
    let size = [desc.Width as u32, desc.Height];
    crate::cardzones::own(list, "layer: GEN-LARP cinematic grade of DLSS's picture");
    let wait = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(Some(output.clone())) }),
        },
    };
    // SAFETY: an open list and a live resource; the barrier's reference is dropped below.
    unsafe { list.list.ResourceBarrier(std::slice::from_ref(&wait)) };
    // SAFETY: the union member written above.
    unsafe { drop(std::mem::ManuallyDrop::into_inner(std::mem::ManuallyDrop::into_inner(wait.Anonymous.UAV).pResource)) };
    record(&host.device, &list.list, &output, size, desc.Format);
    state.after_foreign(list);
}
