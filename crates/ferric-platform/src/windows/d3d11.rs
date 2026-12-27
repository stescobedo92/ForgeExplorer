//! Direct3D 11 transport for the existing WarpUI scene and compiled shaders.
//! Only device setup is transferable. Window ownership and the immediate context
//! stay on the event loop from attachment through the final unbind.
#![allow(unsafe_code)]

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{DXGI_STATUS_OCCLUDED, HMODULE, HWND, RECT},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            Dxgi::{Common::*, *},
        },
        System::{
            RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{GetSystemMetrics, GetWindowThreadProcessId, SM_REMOTESESSION},
    },
    core::{Interface, s},
};

const UHD_770: &str = "Intel(R) UHD Graphics 770";
const MAX_SIDE: u32 = 16384;

/// An unavailable, stale or failed native resource always asks the caller to
/// discard this whole device and resume normal adapter selection.
#[derive(Debug, Clone, Copy)]
pub struct Unavailable;
type Result<T> = std::result::Result<T, Unavailable>;

impl From<windows::core::Error> for Unavailable {
    fn from(_: windows::core::Error) -> Self {
        Self
    }
}

fn eligible(vendor: u32, flags: u32, name: &str) -> bool {
    vendor == 0x8086 && flags == 0 && name == UHD_770
}

fn local_console() -> bool {
    let mut session = u32::MAX;
    // SAFETY: a live output is passed for this process only. Fail closed when
    // the desktop is remote, disconnected or in a session transition.
    unsafe {
        GetSystemMetrics(SM_REMOTESESSION) == 0
            && ProcessIdToSessionId(std::process::id(), &mut session).is_ok()
            && session != u32::MAX
            && WTSGetActiveConsoleSessionId() == session
    }
}

fn valid_size([w, h]: [u32; 2]) -> bool {
    (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h)
}

fn check_upload(size: [u32; 2], [x, y]: [u32; 2], extent: [u32; 2], bytes: usize) -> Result<u32> {
    if !valid_size(size)
        || !valid_size(extent)
        || x > size[0].saturating_sub(extent[0])
        || y > size[1].saturating_sub(extent[1])
        || extent[0] > size[0]
        || extent[1] > size[1]
        || bytes != extent[0] as usize * extent[1] as usize * 4
    {
        return Err(Unavailable);
    }
    Ok(extent[0] * 4)
}

/// A device selected without any HWND, software rasterizer or fallback driver.
pub struct Hardware {
    factory: IDXGIFactory2,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    programs: [Program; 3],
    quad: ID3D11Buffer,
    blend: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
}

impl Hardware {
    pub fn probe() -> Result<Self> {
        // SAFETY: DXGI creates the factory for the requested interface. Only
        // descriptors of successfully enumerated, live adapters are queried.
        let (factory, adapter, id) = unsafe {
            if !local_console() {
                return Err(Unavailable);
            }
            let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
            let mut selected = None;
            for i in 0.. {
                let adapter = match factory.EnumAdapters1(i) {
                    Ok(a) => a,
                    Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(_) => return Err(Unavailable),
                };
                let desc = adapter.GetDesc1()?;
                if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let len = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .ok_or(Unavailable)?;
                let name = String::from_utf16(&desc.Description[..len]).map_err(|_| Unavailable)?;
                if selected.is_some() || !eligible(desc.VendorId, desc.Flags, &name) {
                    return Err(Unavailable);
                }
                selected = Some((adapter, desc.AdapterLuid));
            }
            let (adapter, id) = selected.ok_or(Unavailable)?;
            (factory, adapter, id)
        };
        let mut device = None;
        let mut context = None;
        // SAFETY: explicit hardware adapter with UNKNOWN driver type, null
        // software module and live writable COM outputs. No single-thread flag.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or(Unavailable)?;
        let context = context.ok_or(Unavailable)?;
        // SAFETY: query the actual DXGI adapter of the newly-created device.
        let actual = unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()? };
        if actual.AdapterLuid.LowPart != id.LowPart
            || actual.AdapterLuid.HighPart != id.HighPart
            || actual.VendorId != 0x8086
        {
            return Err(Unavailable);
        }
        let programs = [
            Program::new(
                &device,
                include_bytes!(concat!(env!("OUT_DIR"), "/rect.vs.cso")),
                include_bytes!(concat!(env!("OUT_DIR"), "/rect.ps.cso")),
                &[F4, F2, F4, F2, F4, F4, F2, F4, F2, F4, F4, F2, F3],
            )?,
            Program::new(
                &device,
                include_bytes!(concat!(env!("OUT_DIR"), "/image.vs.cso")),
                include_bytes!(concat!(env!("OUT_DIR"), "/image.ps.cso")),
                &[F4, F4, DXGI_FORMAT_R32_UINT, F4],
            )?,
            Program::new(
                &device,
                include_bytes!(concat!(env!("OUT_DIR"), "/glyph.vs.cso")),
                include_bytes!(concat!(env!("OUT_DIR"), "/glyph.ps.cso")),
                &[
                    F4,
                    F4,
                    DXGI_FORMAT_R32_FLOAT,
                    DXGI_FORMAT_R32_FLOAT,
                    F4,
                    DXGI_FORMAT_R32_SINT,
                ],
            )?,
        ];
        let quad = constant(
            &device,
            D3D11_BIND_VERTEX_BUFFER,
            &[0., 0., 1., 0., 0., 1., 1., 1.],
        )?;
        let mut blend = None;
        let mut sampler = None;
        let mut rasterizer = None;
        let mut desc = D3D11_BLEND_DESC::default();
        desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_SRC_ALPHA,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        // SAFETY: fully initialized descriptors live through each synchronous
        // creation call. No descriptor contains borrowed or application pointers.
        unsafe {
            device.CreateBlendState(&desc, Some(&mut blend))?;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rasterizer),
            )?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxAnisotropy: 1,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
        }
        Ok(Self {
            factory,
            device,
            context,
            programs,
            quad,
            blend: blend.ok_or(Unavailable)?,
            sampler: sampler.ok_or(Unavailable)?,
            rasterizer: rasterizer.ok_or(Unavailable)?,
        })
    }

    pub fn attach(self, owner: impl HasWindowHandle + 'static, size: [u32; 2]) -> Result<Canvas> {
        let RawWindowHandle::Win32(win) = owner.window_handle().map_err(|_| Unavailable)?.as_raw()
        else {
            return Err(Unavailable);
        };
        let hwnd = HWND(win.hwnd.get() as *mut _);
        if !valid_size(size) {
            return Err(Unavailable);
        }
        // Flip a detachable composition visual instead of changing the HWND's
        // presentation model. WGL can then recover on the same window.
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size[0],
            Height: size[1],
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: live HWND from a retained owner, on its creating thread. The
        // device and factory belong to the same adapter. No exclusive mode.
        let (swap, compositor, root) = unsafe {
            if !local_console()
                || GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId()
                || !self.factory.IsCurrent().as_bool()
            {
                return Err(Unavailable);
            }
            let swap = self
                .factory
                .CreateSwapChainForComposition(&self.device, &desc, None)?;
            let dxgi = self.device.cast::<IDXGIDevice>()?;
            let compositor: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let root = compositor.CreateTargetForHwnd(hwnd, true)?;
            let visual = compositor.CreateVisual()?;
            visual.SetContent(&swap)?;
            root.SetRoot(&visual)?;
            compositor.Commit()?;
            (swap, compositor, root)
        };
        let mut canvas = Canvas {
            target: None,
            constants: None,
            root,
            compositor,
            swap,
            hw: self,
            size,
            _owner: Box::new(owner),
        };
        canvas.create_target()?;
        Ok(canvas)
    }
}

fn constant(device: &ID3D11Device, bind: D3D11_BIND_FLAG, data: &[f32]) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: std::mem::size_of_val(data)
            .try_into()
            .map_err(|_| Unavailable)?,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let src = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr().cast(),
        ..Default::default()
    };
    let mut buffer = None;
    // SAFETY: the initial data points to exactly ByteWidth initialized bytes
    // for the entire call. The device copies it before returning.
    unsafe {
        device.CreateBuffer(&desc, Some(&src), Some(&mut buffer))?;
    }
    buffer.ok_or(Unavailable)
}

const F2: DXGI_FORMAT = DXGI_FORMAT_R32G32_FLOAT;
const F3: DXGI_FORMAT = DXGI_FORMAT_R32G32B32_FLOAT;
const F4: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;

struct Program {
    layout: ID3D11InputLayout,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    stride: u32,
    buffer: Option<ID3D11Buffer>,
    capacity: u32,
    instances: u32,
}

impl Program {
    fn new(
        device: &ID3D11Device,
        vertex: &[u8],
        pixel: &[u8],
        fields: &[DXGI_FORMAT],
    ) -> Result<Self> {
        let mut vs = None;
        let mut ps = None;
        let mut layout = None;
        let mut stride = 0;
        let mut elements = vec![D3D11_INPUT_ELEMENT_DESC {
            SemanticName: s!("LOC"),
            Format: F2,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        }];
        for (index, &format) in fields.iter().enumerate() {
            elements.push(D3D11_INPUT_ELEMENT_DESC {
                SemanticName: s!("LOC"),
                SemanticIndex: index as u32 + 1,
                Format: format,
                InputSlot: 1,
                AlignedByteOffset: stride,
                InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
                InstanceDataStepRate: 1,
            });
            stride += match format {
                F4 => 16,
                F3 => 12,
                F2 => 8,
                _ => 4,
            };
        }
        // SAFETY: the shader slices come only from the three build-time WGSL
        // inputs. Semantic names are NUL-terminated statics. COM outputs are exclusive.
        unsafe {
            device.CreateVertexShader(vertex, None, Some(&mut vs))?;
            device.CreatePixelShader(pixel, None, Some(&mut ps))?;
            device.CreateInputLayout(&elements, vertex, Some(&mut layout))?;
        }
        Ok(Self {
            layout: layout.ok_or(Unavailable)?,
            vs: vs.ok_or(Unavailable)?,
            ps: ps.ok_or(Unavailable)?,
            stride,
            buffer: None,
            capacity: 0,
            instances: 0,
        })
    }
}

/// Bindings are local to their creating device.
pub struct Texture {
    device: ID3D11Device,
    image: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: [u32; 2],
}

pub enum Batch {
    Rect,
    Image,
    Glyph,
}

/// The window must outlive the swap chain. The trait object is intentionally
/// neither Send nor Sync, even if the particular window owner is thread-safe.
pub struct Canvas {
    target: Option<ID3D11RenderTargetView>,
    constants: Option<ID3D11Buffer>,
    root: IDCompositionTarget,
    compositor: IDCompositionDevice,
    swap: IDXGISwapChain1,
    hw: Hardware,
    size: [u32; 2],
    _owner: Box<dyn HasWindowHandle>,
}

impl Canvas {
    pub fn device_name(&self) -> &'static str {
        UHD_770
    }

    fn create_target(&mut self) -> Result<()> {
        // SAFETY: only buffer zero of this canvas's flip-model swap chain
        // is referenced. Resize drops the view before touching the chain.
        unsafe {
            let image: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            self.hw
                .device
                .CreateRenderTargetView(&image, None, Some(&mut self.target))?;
        }
        let [w, h] = self.size;
        self.constants = Some(constant(
            &self.hw.device,
            D3D11_BIND_CONSTANT_BUFFER,
            &[w as f32, h as f32, 0., 0.],
        )?);
        Ok(())
    }

    pub fn texture(&self, size: [u32; 2], rgba: Option<&[u8]>) -> Result<Texture> {
        if !valid_size(size) {
            return Err(Unavailable);
        }
        let data = match rgba {
            Some(pixels) => Some(D3D11_SUBRESOURCE_DATA {
                pSysMem: pixels.as_ptr().cast(),
                SysMemPitch: check_upload(size, [0, 0], size, pixels.len())?,
                ..Default::default()
            }),
            None => None,
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0
                | if data.is_none() {
                    D3D11_BIND_RENDER_TARGET.0
                } else {
                    0
                }) as u32,
            ..Default::default()
        };
        let mut image = None;
        let mut view = None;
        let device = &self.hw.device;
        // SAFETY: one tightly packed, length-checked RGBA mip or a new atlas.
        // Zero the entire atlas before sampling so filtering never reads stale data.
        unsafe {
            device.CreateTexture2D(
                &desc,
                data.as_ref().map(std::ptr::from_ref),
                Some(&mut image),
            )?;
            let image = image.ok_or(Unavailable)?;
            if data.is_none() {
                let mut target = None;
                device.CreateRenderTargetView(&image, None, Some(&mut target))?;
                self.hw
                    .context
                    .ClearRenderTargetView(&target.ok_or(Unavailable)?, &[0.; 4]);
            }
            device.CreateShaderResourceView(&image, None, Some(&mut view))?;
            Ok(Texture {
                device: device.clone(),
                image,
                view: view.ok_or(Unavailable)?,
                size,
            })
        }
    }

    pub fn write(
        &self,
        texture: &Texture,
        origin: [u32; 2],
        size: [u32; 2],
        rgba: &[u8],
    ) -> Result<()> {
        if self.hw.device != texture.device {
            return Err(Unavailable);
        }
        let pitch = check_upload(texture.size, origin, size, rgba.len())?;
        let region = D3D11_BOX {
            left: origin[0],
            top: origin[1],
            front: 0,
            right: origin[0] + size[0],
            bottom: origin[1] + size[1],
            back: 1,
        };
        // SAFETY: region is nonempty and inside mip zero. Every row of src
        // is initialized, including the final row, and copied synchronously.
        unsafe {
            self.hw.context.UpdateSubresource(
                &texture.image,
                0,
                Some(&region),
                rgba.as_ptr().cast(),
                pitch,
                0,
            );
        }
        Ok(())
    }

    /// Return temporary geometry and driver scratch allocations after a period
    /// of inactivity. Glyph pages and shaders stay available for the next input.
    pub fn idle(&mut self) {
        // SAFETY: only the owning event thread uses the immediate context.
        // begin() rebinds all pipeline state before the next frame.
        unsafe {
            self.hw.context.ClearState();
            for program in &mut self.hw.programs {
                program.buffer = None;
                program.capacity = 0;
                program.instances = 0;
            }
            if let Ok(device) = self.hw.device.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    pub fn begin(&mut self, size: [u32; 2]) -> Result<()> {
        // SAFETY: the canvas retains both devices and the factory. Even if
        // the adapter list is current the composition device may have reset.
        let current = unsafe {
            self.hw.factory.IsCurrent().as_bool() && self.compositor.CheckDeviceState()?.as_bool()
        };
        if !valid_size(size) || !current || !local_console() {
            return Err(Unavailable);
        }
        if size != self.size {
            // SAFETY: clear all bound views and release the only retained view
            // of the old back buffer. No references to it leave this module.
            unsafe {
                self.hw.context.ClearState();
                self.target = None;
                self.hw.context.Flush();
                self.swap.ResizeBuffers(
                    0,
                    size[0],
                    size[1],
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            self.size = size;
            self.create_target()?;
        }
        let target = self.target.as_ref().ok_or(Unavailable)?;
        let ctx = &self.hw.context;
        // SAFETY: all state objects were created on this device. Viewport and
        // constants are sized to the currently attached, nonzero surface.
        unsafe {
            ctx.ClearRenderTargetView(target, &[0.; 4]);
            ctx.OMSetRenderTargets(Some(std::slice::from_ref(&self.target)), None);
            ctx.OMSetBlendState(&self.hw.blend, None, u32::MAX);
            ctx.RSSetState(&self.hw.rasterizer);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: size[0] as f32,
                Height: size[1] as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.IASetVertexBuffers(0, 1, Some(&Some(self.hw.quad.clone())), Some(&8), Some(&0));
            ctx.VSSetConstantBuffers(0, Some(std::slice::from_ref(&self.constants)));
            ctx.PSSetSamplers(0, Some(&[Some(self.hw.sampler.clone())]));
        }
        Ok(())
    }

    /// Reuse one dynamic buffer per instance layout. Only the initialized
    /// prefix may be drawn, including after a smaller frame or failed upload.
    pub fn upload(&mut self, kind: Batch, stride: usize, bytes: &[u8]) -> Result<()> {
        let program = &mut self.hw.programs[kind as usize];
        program.instances = 0;
        if stride != program.stride as usize || !bytes.len().is_multiple_of(stride) {
            return Err(Unavailable);
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let len = u32::try_from(bytes.len()).map_err(|_| Unavailable)?;
        if len > program.capacity {
            let capacity = len.checked_next_power_of_two().ok_or(Unavailable)?;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: capacity,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut buffer = None;
            // SAFETY: a nonempty write-discard buffer with no initial data.
            unsafe {
                self.hw
                    .device
                    .CreateBuffer(&desc, None, Some(&mut buffer))?;
            }
            program.buffer = buffer;
            program.capacity = capacity;
        }
        let buffer = program.buffer.as_ref().ok_or(Unavailable)?;
        let ctx = &self.hw.context;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: Map succeeds before copying into a fresh writable range
        // of ByteWidth >= bytes.len(). No mapped pointer is exposed or aliased.
        // Unmap pairs with every successful Map, with no intervening fallible call.
        unsafe {
            ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            if !mapped.pData.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.pData.cast(), bytes.len());
            }
            ctx.Unmap(buffer, 0);
        }
        if mapped.pData.is_null() {
            return Err(Unavailable);
        }
        program.instances = len / program.stride;
        Ok(())
    }

    pub fn clip(&self, bounds: [u32; 4]) -> Result<()> {
        let [left, top, right, bottom] = bounds;
        if left >= right || top >= bottom || right > self.size[0] || bottom > self.size[1] {
            return Err(Unavailable);
        }
        // SAFETY: bounds are nonempty and limited to the hardware viewport.
        unsafe {
            self.hw.context.RSSetScissorRects(Some(&[RECT {
                left: left as i32,
                top: top as i32,
                right: right as i32,
                bottom: bottom as i32,
            }]));
        }
        Ok(())
    }

    pub fn draw(
        &self,
        kind: Batch,
        first: usize,
        count: usize,
        texture: Option<&Texture>,
    ) -> Result<()> {
        if matches!(kind, Batch::Rect) != texture.is_none()
            || texture.is_some_and(|tex| tex.device != self.hw.device)
        {
            return Err(Unavailable);
        }
        let program = &self.hw.programs[kind as usize];
        if first
            .checked_add(count)
            .is_none_or(|end| end > program.instances as usize)
        {
            return Err(Unavailable);
        }
        let ctx = &self.hw.context;
        // SAFETY: one matching instance layout and initialized vertex range.
        // Slot zero is the four-vertex quad. Textures belong to this device.
        unsafe {
            ctx.IASetInputLayout(&program.layout);
            ctx.IASetVertexBuffers(1, 1, Some(&program.buffer), Some(&program.stride), Some(&0));
            ctx.VSSetShader(&program.vs, None);
            ctx.PSSetShader(&program.ps, None);
            ctx.PSSetShaderResources(0, Some(&[texture.map(|value| value.view.clone())]));
            ctx.DrawInstanced(4, count as u32, 0, first as u32);
        }
        Ok(())
    }

    /// False means temporarily occluded. The device is still valid.
    pub fn present(&self) -> Result<bool> {
        // SAFETY: the chain and its owning HWND are live on the event thread.
        unsafe {
            self.hw.context.PSSetShaderResources(0, Some(&[None]));
            let status = self.swap.Present(0, DXGI_PRESENT(0));
            status.ok()?;
            Ok(status != DXGI_STATUS_OCCLUDED)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: only this thread owns the immediate context. Unbind before
        // releasing the swap chain and the window, even on the fallback path.
        unsafe {
            let _ = self.root.SetRoot(None::<&IDCompositionVisual>);
            let _ = self.compositor.Commit();
            self.hw.context.ClearState();
            self.target = None;
            self.hw.context.Flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_a_known_local_hardware_device() {
        assert!(eligible(0x8086, 0, UHD_770));
        assert!(!eligible(
            0x8086,
            DXGI_ADAPTER_FLAG_REMOTE.0 as u32,
            UHD_770
        ));
        assert!(!eligible(
            0x8086,
            DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32,
            UHD_770
        ));
        assert!(!eligible(0x8086, 0, "Intel(R) UHD Graphics 620"));
        assert!(!eligible(0x1414, 0, UHD_770));
    }

    #[test]
    fn upload_checks_exact_length_and_both_edges() {
        assert_eq!(
            check_upload([256, 256], [254, 253], [2, 3], 24).ok(),
            Some(8)
        );
        for (point, extent, bytes) in [
            ([0, 0], [2, 3], 23),
            ([0, 0], [2, 3], 25),
            ([0, 0], [0, 1], 0),
            ([255, 0], [2, 3], 24),
            ([0, 254], [2, 3], 24),
            ([u32::MAX, 0], [1, 1], 4),
            ([0, 0], [u32::MAX, u32::MAX], 4),
            ([0, 0], [257, 1], 1028),
        ] {
            assert!(check_upload([256, 256], point, extent, bytes).is_err());
        }
        assert!(check_upload([MAX_SIDE + 1, 1], [0, 0], [1, 1], 4).is_err());
    }
}
