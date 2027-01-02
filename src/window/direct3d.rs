//! Draws egui's output with Direct3D 11.
//!
//! On Windows this takes far less memory than OpenGL, whose drivers bring a lot with
//! them, and it's what lets mpv show video without copying it through memory.

use crate::mpv::{Gpu, Renderer};
use crate::report;
use egui::epaint::{ClippedPrimitive, ColorImage, ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{Color32, TextureId, TexturesDelta};
use std::collections::HashMap;
use std::mem::{offset_of, size_of};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface as _, Result, s};

const SWAP_CHAIN_FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

/// A texture and how shaders see it.
struct Texture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

/// A buffer that's filled anew for every frame.
struct Buffer {
    buffer: ID3D11Buffer,
    bind: D3D11_BIND_FLAG,
    size: usize,
}

pub struct Painter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    /// Of the swap chain, in pixels.
    size: [u32; 2],

    vertex_shader: ID3D11VertexShader,
    pixel_shader: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
    screen: Buffer,
    vertices: Buffer,
    indices: Buffer,

    textures: HashMap<TextureId, Texture>,
}

impl Painter {
    /// The painter has to be dropped before the window.
    pub fn new(window: HWND) -> Result<Self> {
        let (device, context) = create_device()?;
        // SAFETY: The window exists, and all structures describe what they should.
        unsafe {
            let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
            report::set_graphics(describe(&adapter));
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Format: SWAP_CHAIN_FORMAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let swap_chain = factory.CreateSwapChainForHwnd(&device, window, &raw const description, None, None)?;
            // Otherwise Alt+Enter switches to DXGI's own kind of full screen.
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES)?;
            let size = swap_chain.GetDesc1()?;

            let (mut vertex_shader, mut pixel_shader, mut layout) = (None, None, None);
            let vertex_code = include_bytes!("vertex.cso");
            device.CreateVertexShader(vertex_code, None, Some(&raw mut vertex_shader))?;
            device.CreatePixelShader(include_bytes!("pixel.cso"), None, Some(&raw mut pixel_shader))?;
            let field = |name, format, offset: usize| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: format,
                AlignedByteOffset: offset as u32,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            let fields = [
                field(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, offset_of!(Vertex, pos)),
                field(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, offset_of!(Vertex, uv)),
                field(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, offset_of!(Vertex, color)),
            ];
            device.CreateInputLayout(&fields, vertex_code, Some(&raw mut layout))?;

            let (mut blend, mut rasterizer, mut sampler) = (None, None, None);
            // egui's colors have their opacity multiplied in already.
            let mut blending = D3D11_BLEND_DESC::default();
            blending.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_INV_DEST_ALPHA,
                DestBlendAlpha: D3D11_BLEND_ONE,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&raw const blending, Some(&raw mut blend))?;
            let rasterizing = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                // egui's triangles face either way.
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ScissorEnable: true.into(),
                ..Default::default()
            };
            device.CreateRasterizerState(&raw const rasterizing, Some(&raw mut rasterizer))?;
            // The only kind of texture in Jellyrust is smooth and isn't repeated.
            let sampling = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                ..Default::default()
            };
            device.CreateSamplerState(&raw const sampling, Some(&raw mut sampler))?;

            Ok(Self {
                size: [size.Width, size.Height],
                vertex_shader: some(vertex_shader)?,
                pixel_shader: some(pixel_shader)?,
                layout: some(layout)?,
                blend: some(blend)?,
                rasterizer: some(rasterizer)?,
                sampler: some(sampler)?,
                screen: Buffer::new(&device, D3D11_BIND_CONSTANT_BUFFER, 16)?,
                vertices: Buffer::new(&device, D3D11_BIND_VERTEX_BUFFER, 64 * 1024)?,
                indices: Buffer::new(&device, D3D11_BIND_INDEX_BUFFER, 32 * 1024)?,
                textures: HashMap::new(),
                device,
                context,
                swap_chain,
            })
        }
    }

    pub fn gpu(&self) -> Gpu {
        Gpu(self.device.clone())
    }

    /// Draws a frame, which `present` then shows. `textures` ends up empty.
    pub fn paint(
        &mut self,
        size: [u32; 2],
        pixels_per_point: f32,
        background: [f32; 4],
        primitives: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
    ) -> Result<()> {
        for (id, changes) in textures.set.drain() {
            for change in changes {
                self.set_texture(id, &change)?;
            }
        }
        let size = size.map(|side| side.max(1));
        if size != self.size {
            // Nothing may refer to the old buffers, not even as part of some state.
            // SAFETY: No preconditions.
            unsafe {
                self.context.ClearState();
                self.swap_chain.ResizeBuffers(0, size[0], size[1], DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            }
            self.size = size;
        }
        self.upload_meshes(primitives)?;
        let points = size.map(|side| side as f32 / pixels_per_point);
        self.screen.fill(&self.device, &self.context, 16, |out| {
            out[..8].copy_from_slice(bytemuck::cast_slice(&points));
        })?;

        let mut view = None;
        // SAFETY: The swap chain has a first buffer, and everything is from one device.
        let target: ID3D11Texture2D = unsafe {
            let target = self.swap_chain.GetBuffer(0)?;
            self.device.CreateRenderTargetView(&target, None, Some(&raw mut view))?;
            target
        };
        let view = some(view)?;
        // SAFETY: As above.
        unsafe { self.context.ClearRenderTargetView(&view, &background) };
        self.set_state(&view);

        let (mut first_index, mut first_vertex) = (0, 0);
        for ClippedPrimitive { clip_rect, primitive } in primitives {
            match primitive {
                Primitive::Mesh(mesh) => {
                    let clip = *clip_rect * pixels_per_point;
                    self.draw(mesh, clip, first_index, first_vertex);
                    first_index += mesh.indices.len() as u32;
                    first_vertex += mesh.vertices.len() as i32;
                }
                Primitive::Callback(callback) => {
                    // The only one is for video, and covers the window.
                    if let Some(video) = callback.callback.downcast_ref::<Renderer>() {
                        // SAFETY: No preconditions. mpv expects the defaults.
                        unsafe { self.context.ClearState() };
                        video.draw(&target);
                        self.set_state(&view);
                    }
                }
                // For embedding other programs' views.
                Primitive::Clear(_) => {}
            }
        }
        for id in textures.free.drain() {
            self.textures.remove(&id);
        }
        Ok(())
    }

    /// Shows what was painted, after waiting for the screen. Returns whether any of
    /// the window can be seen. If not, there was no waiting.
    pub fn present(&self) -> Result<bool> {
        // SAFETY: No preconditions.
        let result = unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)) };
        result.ok()?;
        Ok(result == S_OK)
    }

    fn set_state(&self, view: &ID3D11RenderTargetView) {
        let context = &self.context;
        let [width, height] = self.size.map(|side| side as f32);
        let viewport = D3D11_VIEWPORT { Width: width, Height: height, MaxDepth: 1.0, ..Default::default() };
        let (stride, offset) = (size_of::<Vertex>() as u32, 0);
        let vertices = Some(self.vertices.buffer.clone());
        // SAFETY: Everything is from the same device, and the pointers are only used
        // during the calls.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.OMSetDepthStencilState(None, 0);
            context.RSSetState(&self.rasterizer);
            context.RSSetViewports(Some(&[viewport]));
            context.IASetInputLayout(&self.layout);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetVertexBuffers(
                0,
                1,
                Some(&raw const vertices),
                Some(&raw const stride),
                Some(&raw const offset),
            );
            context.IASetIndexBuffer(&self.indices.buffer, DXGI_FORMAT_R32_UINT, 0);
            context.VSSetShader(&self.vertex_shader, None);
            context.VSSetConstantBuffers(0, Some(&[Some(self.screen.buffer.clone())]));
            context.PSSetShader(&self.pixel_shader, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
        }
    }

    fn draw(&self, mesh: &Mesh, clip: egui::Rect, first_index: u32, first_vertex: i32) {
        let Some(texture) = self.textures.get(&mesh.texture_id) else { return };
        let [width, height] = self.size.map(|side| side as f32);
        let clip = RECT {
            left: clip.min.x.round().clamp(0.0, width) as i32,
            top: clip.min.y.round().clamp(0.0, height) as i32,
            right: clip.max.x.round().clamp(0.0, width) as i32,
            bottom: clip.max.y.round().clamp(0.0, height) as i32,
        };
        if clip.left >= clip.right || clip.top >= clip.bottom {
            return;
        }
        // SAFETY: `upload_meshes` has put this mesh at these places.
        unsafe {
            self.context.RSSetScissorRects(Some(&[clip]));
            self.context.PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
            self.context.DrawIndexed(mesh.indices.len() as u32, first_index, first_vertex);
        }
    }

    /// Puts all meshes into one buffer, so the driver has to keep only that one
    /// until the graphics card is done with it.
    fn upload_meshes(&mut self, primitives: &[ClippedPrimitive]) -> Result<()> {
        let meshes = || {
            primitives.iter().filter_map(|p| match &p.primitive {
                Primitive::Mesh(mesh) => Some(mesh),
                _ => None,
            })
        };
        let size: usize = meshes().map(|mesh| mesh.vertices.len() * size_of::<Vertex>()).sum();
        self.vertices.fill(&self.device, &self.context, size, |mut out| {
            for mesh in meshes() {
                let (start, rest) = out.split_at_mut(mesh.vertices.len() * size_of::<Vertex>());
                start.copy_from_slice(bytemuck::cast_slice(&mesh.vertices));
                out = rest;
            }
        })?;
        let size: usize = meshes().map(|mesh| mesh.indices.len() * size_of::<u32>()).sum();
        self.indices.fill(&self.device, &self.context, size, |mut out| {
            for mesh in meshes() {
                let (start, rest) = out.split_at_mut(mesh.indices.len() * size_of::<u32>());
                start.copy_from_slice(bytemuck::cast_slice(&mesh.indices));
                out = rest;
            }
        })
    }

    fn set_texture(&mut self, id: TextureId, change: &ImageDelta) -> Result<()> {
        let ImageData::Color(image) = &change.image;
        let [width, height] = image.resolution().map(|side| side as u32);
        let pixels: &[u8] = bytemuck::cast_slice(image.pixels());
        // `image` and the pixels must agree, because Direct3D reads that much.
        if width == 0 || height == 0 || pixels.len() != width as usize * height as usize * 4 {
            return Ok(());
        }
        if let Some([x, y]) = change.pos.map(|pos| pos.map(|side| side as u32)) {
            let Some(texture) = self.textures.get(&id) else { return Ok(()) };
            let area = D3D11_BOX { left: x, top: y, front: 0, right: x + width, bottom: y + height, back: 1 };
            let mut description = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: The area is inside the texture, and the pixels are as many as it has.
            unsafe {
                texture.texture.GetDesc(&raw mut description);
                if area.right <= description.Width && area.bottom <= description.Height {
                    self.context.UpdateSubresource(
                        &texture.texture,
                        0,
                        Some(&raw const area),
                        pixels.as_ptr().cast(),
                        width * 4,
                        0,
                    );
                }
            }
            return Ok(());
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            // Only the font texture is ever changed.
            Usage: if id == TextureId::default() { D3D11_USAGE_DEFAULT } else { D3D11_USAGE_IMMUTABLE },
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data =
            D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: width * 4, ..Default::default() };
        let (mut texture, mut view) = (None, None);
        // SAFETY: The pixels are as many as the description says.
        let texture = unsafe {
            self.device.CreateTexture2D(&raw const description, Some(&raw const data), Some(&raw mut texture))?;
            let texture = some(texture)?;
            self.device.CreateShaderResourceView(&texture, None, Some(&raw mut view))?;
            Texture { texture, view: some(view)? }
        };
        self.textures.insert(id, texture);
        Ok(())
    }

    /// What was painted. Call it before `present`.
    pub fn screenshot(&self) -> Result<ColorImage> {
        // SAFETY: The copy has the same size and format as the original, and the rows
        // are read while it's mapped.
        unsafe {
            let source: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            let mut description = D3D11_TEXTURE2D_DESC::default();
            source.GetDesc(&raw mut description);
            description.Usage = D3D11_USAGE_STAGING;
            description.BindFlags = 0;
            description.MiscFlags = 0;
            description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut copy = None;
            self.device.CreateTexture2D(&raw const description, None, Some(&raw mut copy))?;
            let copy = some(copy)?;
            self.context.CopyResource(&copy, &source);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&raw mut map))?;
            let (width, height) = (description.Width as usize, description.Height as usize);
            let mut pixels = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                let row = std::slice::from_raw_parts(row, width * 4);
                pixels.extend(row.as_chunks().0.iter().map(|[b, g, r, _]| Color32::from_rgb(*r, *g, *b)));
            }
            self.context.Unmap(&copy, 0);
            Ok(ColorImage::new([width, height], pixels))
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // The swap chain is only really gone once nothing uses it and the work is
        // done. Until then, the window can't get a new one.
        self.textures.clear();
        // SAFETY: No preconditions.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }
}

impl Buffer {
    fn new(device: &ID3D11Device, bind: D3D11_BIND_FLAG, size: usize) -> Result<Self> {
        let description = D3D11_BUFFER_DESC {
            ByteWidth: u32::try_from(size).map_err(|_| E_FAIL)?,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: bind.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..Default::default()
        };
        let mut buffer = None;
        // SAFETY: The description is valid.
        unsafe { device.CreateBuffer(&raw const description, None, Some(&raw mut buffer))? };
        Ok(Self { buffer: some(buffer)?, bind, size })
    }

    /// Replaces the content with `size` bytes, which `write` must only write to.
    fn fill(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        size: usize,
        write: impl FnOnce(&mut [u8]),
    ) -> Result<()> {
        if size == 0 {
            return Ok(());
        }
        if size > self.size {
            *self = Self::new(device, self.bind, size.next_power_of_two())?;
        }
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: The mapped memory is at least as large as the buffer, and nothing
        // else refers to it until it's unmapped.
        unsafe {
            context.Map(&self.buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&raw mut map))?;
            write(std::slice::from_raw_parts_mut(map.pData.cast(), size));
            context.Unmap(&self.buffer, 0);
        }
        Ok(())
    }
}

/// Direct3D reports success whenever it returns something.
fn some<T>(created: Option<T>) -> Result<T> {
    created.ok_or_else(|| E_FAIL.into())
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let create = |driver: D3D_DRIVER_TYPE, flags| {
        let (mut device, mut context) = (None, None);
        // SAFETY: The pointers are valid, and no adapter goes with these driver types.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                Some(&raw mut context),
            )?;
        }
        Ok((some(device)?, some(context)?))
    };
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    create(D3D_DRIVER_TYPE_HARDWARE, flags | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
        .or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE, flags))
        // Without a graphics card, Windows can do the drawing itself.
        .or_else(|_| create(D3D_DRIVER_TYPE_WARP, flags))
}

/// The graphics card and its driver's version.
fn describe(adapter: &IDXGIAdapter) -> String {
    // SAFETY: No preconditions.
    unsafe {
        let name = adapter.GetDesc().map(|d| String::from_utf16_lossy(&d.Description)).unwrap_or_default();
        let name = name.trim_end_matches('\0');
        let version = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or_default();
        let part = |shift: u32| (version >> shift) & 0xFFFF;
        format!("{name}, Direct3D 11, driver {}.{}.{}.{}", part(48), part(32), part(16), part(0))
    }
}
