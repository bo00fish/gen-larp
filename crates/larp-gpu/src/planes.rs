//! The display planes of a present, drawn into the window's back buffer.
//!
//! The title hands the display one or two planes with each present
//! (`frame_end`): its back buffer, and, where its video settings ask for a
//! user interface of its own size (its Series S preset does), a second
//! back buffer that its HUD phase draws the whole interface into: start
//! screen, menus, map, HUD (`pass_rphase_hud_postfx_q`; with one plane it
//! draws the interface into a target of its own and lays that over its
//! back buffer itself). Each plane covers the whole screen (the placement
//! it passes is the constant 0, 0, 1, 1) whatever its size, and the
//! console's display lays them over each other.
//!
//! The window's back buffer has the first plane's resolution. Later planes
//! are sampled over the full buffer and blended in the order the title
//! gives them, so a 4K interface scales to a 1080p scene. The interface is
//! premultiplied by its alpha when drawn into its cleared target, so the
//! composition uses blend factors one and one minus source alpha.
//!
//! Not read in the title: the blend its own one-plane path uses for the
//! same picture, and the order under an HDR output mode, where `frame_end`
//! gives the interface first (the layer reports no such mode).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const SOURCE: &str = r#"
Texture2D<float4> plane : register(t0);
SamplerState stretch : register(s0);
cbuffer Params : register(b0) {
    float paper_white_nits;
    uint flags;
};
struct Corner {
    float4 at : SV_Position;
    float2 uv : TEXCOORD0;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    c.uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(c.uv.x * 2.0 - 1.0, 1.0 - c.uv.y * 2.0, 0.0, 1.0);
    return c;
}
float3 linear_to_pq(float3 nits) {
    float3 y = saturate(nits / 10000.0);
    float3 p = pow(y, 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}
// flags & 4: the scene drawn smaller than it is (a picture bigger than the
// monitor, scaled to it): each pixel the exact area average of the texels
// it covers (a box filter over its footprint), not a bilinear stretch.
float4 area(Corner c, float2 step) {
    uint tw, th;
    plane.GetDimensions(tw, th);
    float2 size = float2(tw, th);
    float2 p0 = (c.uv - step * 0.5) * size;
    float2 p1 = (c.uv + step * 0.5) * size;
    int2 i0 = int2(floor(p0));
    int2 i1 = min(int2(ceil(p1)) - 1, i0 + 5);
    int2 last = int2(tw, th) - 1;
    float4 sum = 0.0;
    float weights = 0.0;
    [loop] for (int y = i0.y; y <= i1.y; y++) {
        float wy = min(p1.y, float(y + 1)) - max(p0.y, float(y));
        if (wy <= 0.0) continue;
        [loop] for (int x = i0.x; x <= i1.x; x++) {
            float wx = min(p1.x, float(x + 1)) - max(p0.x, float(x));
            if (wx <= 0.0) continue;
            float w = wx * wy;
            sum += plane.Load(int3(clamp(int2(x, y), int2(0, 0), last), 0)) * w;
            weights += w;
        }
    }
    return weights > 0.0 ? sum / weights : plane.SampleLevel(stretch, c.uv, 0);
}
// GEN-LARP: the cinematic grade (flags bits 3-4: 1 filmic, 2 vivid, 3
// photoreal) on the finished picture as it is shown (display-referred SDR),
// after the title's own tone mapping and grading.
float gluma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float3 gvibrance(float3 c, float amount) {
    float mx = max(c.r, max(c.g, c.b));
    float mn = min(c.r, min(c.g, c.b));
    float l = gluma(c);
    return max(lerp(float3(l, l, l), c, 1.0 + (amount - 1.0) * (1.0 - (mx - mn))), 0.0);
}
// Contrast about mid-grey that keeps black at black and white at white (no
// crushed shadows, no clipped highlights), on the luminance only so colours
// keep their hue.
float3 gtone(float3 c, float contrast) {
    float l = gluma(c);
    const float p = 0.45;
    float e = 1.0 + contrast;
    float l2 = l < p ? p * pow(saturate(l / p), e) : 1.0 - (1.0 - p) * pow(saturate((1.0 - l) / (1.0 - p)), e);
    return c * (l2 / max(l, 1e-4));
}
// How much a colour looks like skin (red over green over blue, in skin's
// ratios): vibrance spares faces, so they do not turn orange.
float gskin(float3 c) {
    if (!(c.r > c.g && c.g > c.b)) return 0.0;
    float h = (c.g - c.b) / max(c.r - c.b, 1e-4);
    float sat = (c.r - c.b) / max(c.r, 1e-4);
    return saturate(1.0 - abs(h - 0.45) * 3.0) * saturate(sat * 4.0) * saturate((0.75 - sat) * 4.0);
}
float3 gvibrance_skin(float3 c, float amount) {
    return gvibrance(c, lerp(amount, 1.0 + (amount - 1.0) * 0.25, gskin(c)));
}
// Shadows toward `cool`, light toward `warm`, by luminance.
float3 gsplit(float3 c, float3 cool, float3 warm, float amount) {
    float l = gluma(c);
    float3 tint = lerp(cool, warm, smoothstep(0.15, 0.75, l));
    float3 t = c * tint;
    return lerp(c, t * (l / max(gluma(t), 1e-4)), amount);
}
// A soft darkening toward the corners.
float gvignette(float2 uv, float amount) {
    float2 d = (uv - 0.5) * float2(1.0, 0.75);
    return 1.0 - amount * pow(saturate(dot(d, d) * 2.2), 1.6);
}
// Over-bright colours scaled back into range as a whole, so a saturated
// light keeps its hue instead of clipping toward yellow or white.
float3 gfit(float3 c) {
    c = max(c, 0.0);
    return c / max(1.0, max(c.r, max(c.g, c.b)));
}
float3 grade(float3 c, uint mode, Corner k, float2 step) {
    float3 n0 = plane.SampleLevel(stretch, k.uv + float2(-1.5, -0.5) * step, 0).rgb;
    float3 n1 = plane.SampleLevel(stretch, k.uv + float2( 1.5,  0.5) * step, 0).rgb;
    float3 n2 = plane.SampleLevel(stretch, k.uv + float2(-0.5,  1.5) * step, 0).rgb;
    float3 n3 = plane.SampleLevel(stretch, k.uv + float2( 0.5, -1.5) * step, 0).rgb;
    float3 blur = (n0 + n1 + n2 + n3) * 0.25;
    float l = gluma(c);
    // No added detail in bright sky and fog (halos), the deepest shadows
    // (noise) or on skin (pores and noise on faces).
    float mask = saturate((0.85 - l) * 5.0) * saturate(l * 10.0) * (1.0 - 0.6 * gskin(c));
    // Detail on luminance alone: sharper edges without coloured fringes.
    float d = clamp(gluma(c) - gluma(blur), -0.05, 0.05) * mask;
    if (mode == 1u) {
        // Filmic: a soft cinema curve, teal shadows and warm light, a gentle vignette.
        c = c + d * 0.35;
        c = gtone(c, 0.18);
        c = gsplit(c, float3(0.96, 1.0, 1.05), float3(1.05, 1.0, 0.94), 0.5);
        c = gvibrance_skin(c, 1.08);
        c *= gvignette(k.uv, 0.18);
    } else if (mode == 2u) {
        // Vivid: deeper contrast, rich colour, warm Vice light.
        c = c + d * 0.40;
        c = gtone(c, 0.30);
        c = gsplit(c, float3(0.98, 1.0, 1.03), float3(1.05, 1.01, 0.95), 0.6);
        c = gvibrance_skin(c, 1.30);
        c *= gvignette(k.uv, 0.10);
    } else {
        // Photoreal: crisp detail, neutral colour, a light de-haze, true skin.
        c = c + d * 0.55;
        float haze = saturate((l - 0.55) * 2.5) * 0.06;
        c = max(c - haze * (c - l * 0.9), 0.0);
        c = gtone(c, 0.22);
        c = gsplit(c, float3(0.98, 0.995, 1.02), float3(1.02, 1.005, 0.98), 0.5);
        c = gvibrance_skin(c, 1.12);
        c *= gvignette(k.uv, 0.08);
    }
    return saturate(gfit(c));
}
float4 texel(Corner c) : SV_Target {
    float2 step = float2(abs(ddx(c.uv.x)), abs(ddy(c.uv.y)));
    float4 col = ((flags & 4u) != 0u) ? area(c, step) : plane.Sample(stretch, c.uv);
    uint mode = (flags >> 3) & 3u;
    if (mode != 0u) {
        col.rgb = grade(col.rgb, mode, c, step);
    }
    // flags & 2: SDR UI plane over HDR10 PQ back buffer (un-premultiply before sRGB->PQ, then re-premultiply)
    if ((flags & 2u) != 0u) {
        float alpha = saturate(col.a);
        float3 straight = col.rgb / max(alpha, 1e-4);
        float3 lin709 = pow(saturate(straight), 2.2);
        float3 lin2020 = float3(
            0.6274039 * lin709.r + 0.3292830 * lin709.g + 0.0433131 * lin709.b,
            0.0690973 * lin709.r + 0.9195404 * lin709.g + 0.0113623 * lin709.b,
            0.0163914 * lin709.r + 0.0880133 * lin709.g + 0.8955953 * lin709.b
        );
        col.rgb = linear_to_pq(lin2020 * paper_white_nits) * alpha;
        col.a = alpha;
    }
    return col;
}
"#;

/// Views of planes, in a heap of ours used as a ring: a view lasts until
/// its list has run, and a present records one for each plane it draws.
const VIEWS: u32 = 64;

/// What the planes are drawn with: the heap of their views, the root
/// signature, and a pipeline for each back buffer format, blending or not
/// (`None`: the host refused).
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, bool, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(pass) => Some(pass),
        Err(e) => {
            tracing::warn!(error = %e, "present planes: nothing to draw them with, only the first is shown, if it has the window's size");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: 2,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at the live parameter, range and
        // sampler; the blob's bytes are used before it is dropped; plain
        // heap creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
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
                made: Mutex::default(),
            })
        }
    }

    /// The pipeline that draws into a target of `format`, blending over it
    /// (`blend`) or not.
    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT, blend: bool) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, pipeline)) = made.iter().find(|m| (m.0, m.1) == (format.0, blend)) {
            return pipeline.clone();
        }
        let pipeline = match self.make(device, format, blend) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                tracing::warn!(error = %e, format = format.0, blend, "present planes: no pipeline to draw one, it is not shown");
                None
            }
        };
        made.push((format.0, blend, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT, blend: bool) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(SOURCE, s!("texel"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: blend.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

/// Records into `list`, a list of the layer's own, the draw of `plane`
/// over all of `back`: `back` a render target of `size` and `format`,
/// `plane` readable by pixel shaders and viewed as `viewed`; blended over
/// what `back` holds (`blend`) or in place of it. The draw sets the list's
/// descriptor heap, root signature, pipeline, target, viewport, scissor
/// and topology and puts none of them back. False if nothing was drawn.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    blend: bool,
) -> bool {
    draw(host, list, back, size, format, plane, viewed, blend, 0)
}

/// GEN-LARP: the title's finished picture `scene` drawn into all of `back`
/// (not blended): scaled to it with the area filter when bigger (`scaled`),
/// and graded with the cinematic grade `grade` (1 filmic, 2 vivid, 3
/// photoreal; 0 none).
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_scene(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    scene: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    scaled: bool,
    grade: u32,
) -> bool {
    draw(host, list, back, size, format, scene, viewed, false, u32::from(scaled) * 4 | (grade.min(3) << 3))
}

#[allow(clippy::too_many_arguments)]
fn draw(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    blend: bool,
    extra: u32,
) -> bool {
    let Some(pass) = pass(&host.device) else { return false };
    let Some(pipeline) = pass.pipeline(&host.device, format, blend) else { return false };
    let slot = pass.next.fetch_add(1, Ordering::Relaxed) % VIEWS;
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: viewed,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (slot * pass.step) as usize };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) };
    let target = host.rtv(0, Some(back), None);
    // SAFETY: an open list; a slot of our heap; live resources and objects
    // (the pass's own live as long as the process).
    unsafe {
        host.device.CreateShaderResourceView(plane, Some(&view), cpu);
        crate::shows::wrote(cpu, Some(plane), "as a pass's view of a plane");
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(&pipeline);
        list.SetGraphicsRootDescriptorTable(0, gpu);
        let hdr = crate::hdr::hdr_active();
        let flags: u32 = if hdr && blend { 2 } else if hdr { 1 } else { 0 };
        let flags = flags | extra;
        let constants = [crate::hdr::paper_white().to_bits(), flags];
        list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: size[0] as f32,
            Height: size[1] as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: size[0] as i32, bottom: size[1] as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        list.DrawInstanced(3, 1, 0, 0);
    }
    true
}

#[cfg(test)]
mod shader_tests {
    #[test]
    fn the_present_shader_with_its_grade_compiles() {
        use windows::core::s;
        crate::host::compile(super::SOURCE, s!("corner"), s!("vs_5_1")).expect("vertex");
        crate::host::compile(super::SOURCE, s!("texel"), s!("ps_5_1")).expect("pixel with the cinematic grade");
    }
}
